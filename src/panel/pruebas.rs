use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use async_channel::Sender;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, AsyncApp, Bounds, Entity, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};

use super::{Entorno, Inicio, Panel, Pantalla};
use crate::eventos::{Evento, Tecla};
use crate::historial::pruebas::{
    archivo as formato_archivo, carpeta_temporal, html as formato_html, texto as formato_texto,
};
use crate::historial::{Filtro, Historial};
use crate::temporal::CarpetaTemporal;

#[derive(Default)]
struct Registro {
    visible: bool,
    pegados: Vec<(i64, bool)>,
    reintentos: usize,
}

#[derive(Clone, Default)]
struct EntornoPrueba(Rc<RefCell<Registro>>);

impl EntornoPrueba {
    fn visible(&self) -> bool {
        self.0.borrow().visible
    }

    fn pegados(&self) -> Vec<(i64, bool)> {
        self.0.borrow().pegados.clone()
    }

    fn reintentos(&self) -> usize {
        self.0.borrow().reintentos
    }
}

impl Entorno for EntornoPrueba {
    fn visible(&self) -> bool {
        self.0.borrow().visible
    }

    fn mostrar(&self) {
        self.0.borrow_mut().visible = true;
    }

    fn ocultar(&self) {
        self.0.borrow_mut().visible = false;
    }

    fn pedir_pegado(&self, id: i64, sin_formato: bool) {
        self.0.borrow_mut().pegados.push((id, sin_formato));
    }

    fn reintentar_historial(&self) {
        self.0.borrow_mut().reintentos += 1;
    }
}

struct Escenario {
    ruta: PathBuf,
    ventana: AnyWindowHandle,
    panel: Entity<Panel>,
    enviar: Sender<Evento>,
    entorno: EntornoPrueba,
    app: AsyncApp,
    _carpeta: CarpetaTemporal,
}

impl Drop for Escenario {
    fn drop(&mut self) {
        self.panel.update(&mut self.app, |panel, _| panel.soltar_historial());
    }
}

async fn montar(nombre: &str, sembrar: impl FnOnce(&PathBuf), cx: &mut TestAppContext) -> Escenario {
    let carpeta = carpeta_temporal(nombre);
    let ruta = carpeta.archivo("historial.db");
    sembrar(&ruta);
    cx.update(gpui_kit::init);
    cx.update(crate::tema::instalar);
    let (enviar, recibir) = async_channel::unbounded();
    let entorno = EntornoPrueba::default();
    let opciones = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Default::default(),
            size(px(352.), px(400.)),
        ))),
        ..Default::default()
    };
    let ruta_panel = ruta.clone();
    let entorno_panel = Rc::new(entorno.clone());
    let (ventana, panel) = cx
        .update(|cx| {
            gpui_kit::open_window(opciones, cx, |window, cx| {
                cx.new(|cx| {
                    Panel::new(
                        Inicio { ruta: ruta_panel, eventos: recibir, entorno: entorno_panel },
                        window,
                        cx,
                    )
                })
            })
        })
        .expect("abrir ventana de prueba");
    cx.update_window(ventana, |_, window, cx| window.render_frame(cx)).expect("primer cuadro");
    Escenario { ruta, ventana, panel, enviar, entorno, app: cx.to_async(), _carpeta: carpeta }
}

async fn mandar(escenario: &Escenario, evento: Evento, cx: &mut TestAppContext) {
    escenario.enviar.send(evento).await.expect("enviar evento");
    cx.run_until_parked();
    let _ = cx.update_window(escenario.ventana, |_, window, cx| window.render_frame(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn elegida_por_id_al_llegar_copia_y_ctrl_numero_desde_primera_entera(cx: &mut TestAppContext) {
    let escenario = montar(
        "id-y-ctrl",
        |ruta| {
            let mut historial = Historial::abrir(ruta).expect("abrir");
            for numero in 1..=12 {
                let texto = format!("copia numero {numero}");
                historial.guardar(&[formato_texto(&texto)], &texto, Some("Bloc")).expect("guardar");
            }
        },
        cx,
    )
    .await;

    mandar(&escenario, Evento::Alternar, cx).await;
    assert!(escenario.entorno.visible());
    mandar(&escenario, Evento::Tecla(Tecla::Abajo), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Abajo), cx).await;
    let elegida_antes = cx.read_entity(&escenario.panel, |panel, _| panel.elegida);

    {
        let mut historial = Historial::abrir(&escenario.ruta).expect("abrir");
        historial.guardar(&[formato_texto("recien llegada")], "recien llegada", None).expect("nueva");
    }
    mandar(&escenario, Evento::HistorialCambio, cx).await;
    let (elegida_despues, posicion) = cx.read_entity(&escenario.panel, |panel, _| {
        (panel.elegida, panel.posicion_elegida())
    });
    assert_eq!(elegida_despues, elegida_antes);
    assert_eq!(posicion, Some(3));

    cx.update_entity(&escenario.panel, |panel, cx| {
        panel.desplazamiento.set_offset(point(px(0.), px(-140.)));
        cx.notify();
    });
    let _ = cx.update_window(escenario.ventana, |_, window, cx| window.render_frame(cx));
    let (primera, id_esperado) = cx.read_entity(&escenario.panel, |panel, _| {
        let primera = panel.primera_entera();
        (primera, panel.fichas[primera + 1].id)
    });
    assert!(primera >= 3);

    mandar(&escenario, Evento::Tecla(Tecla::Numero(2)), cx).await;
    assert_eq!(escenario.entorno.pegados(), vec![(id_esperado, false)]);
}

#[gpui_kit::test]
async fn borrar_y_deshacer_incluye_ultimo_item(cx: &mut TestAppContext) {
    let escenario = montar(
        "borrar-deshacer",
        |ruta| {
            let mut historial = Historial::abrir(ruta).expect("abrir");
            for texto in ["uno", "dos", "tres"] {
                historial.guardar(&[formato_texto(texto)], texto, None).expect("guardar");
            }
        },
        cx,
    )
    .await;

    mandar(&escenario, Evento::Alternar, cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Abajo), cx).await;
    let borrado = cx.read_entity(&escenario.panel, |panel, _| panel.elegida);
    mandar(&escenario, Evento::Tecla(Tecla::Suprimir), cx).await;
    let (cantidad, aviso) = cx.read_entity(&escenario.panel, |panel, _| {
        (panel.fichas.len(), panel.recien_borrado.is_some())
    });
    assert_eq!((cantidad, aviso), (2, true));

    mandar(&escenario, Evento::Tecla(Tecla::Deshacer), cx).await;
    let (cantidad, elegida) = cx.read_entity(&escenario.panel, |panel, _| {
        (panel.fichas.len(), panel.elegida)
    });
    assert_eq!((cantidad, elegida), (3, borrado));

    for _ in 0..3 {
        mandar(&escenario, Evento::Tecla(Tecla::Suprimir), cx).await;
    }
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.pantalla()), Pantalla::PrimeraVez);
    mandar(&escenario, Evento::Tecla(Tecla::Deshacer), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.fichas.len()), 1);

    mandar(&escenario, Evento::Cerrar, cx).await;
    assert!(!escenario.entorno.visible());
    let historial = Historial::abrir(&escenario.ruta).expect("abrir");
    assert_eq!(historial.deshacer_borrado().expect("purgado"), None);
}

#[gpui_kit::test]
async fn teclado_en_lista_filtros_busqueda_y_pegar_sin_formato(cx: &mut TestAppContext) {
    let escenario = montar(
        "lista-teclas",
        |ruta| {
            let mut historial = Historial::abrir(ruta).expect("abrir");
            historial.guardar(&[formato_archivo("C:\\Obra\\plano.pdf")], "plano.pdf", None).expect("g1");
            historial.guardar(&formato_html("Texto con formato"), "Texto con formato", None).expect("g2");
            historial.guardar(&[formato_texto("Texto simple")], "Texto simple", None).expect("g3");
        },
        cx,
    )
    .await;

    mandar(&escenario, Evento::Alternar, cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Abajo), cx).await;
    let id_formato = cx.read_entity(&escenario.panel, |panel, _| panel.elegida).expect("elegida");
    mandar(&escenario, Evento::Tecla(Tecla::Enter { sin_formato: true }), cx).await;
    assert_eq!(escenario.entorno.pegados(), vec![(id_formato, true)]);

    mandar(&escenario, Evento::Tecla(Tecla::Fijar), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Tab { atras: false }), cx).await;
    let (filtro, fichas) = cx.read_entity(&escenario.panel, |panel, _| (panel.filtro, panel.fichas.len()));
    assert_eq!((filtro, fichas), (Filtro::Fijados, 1));

    mandar(&escenario, Evento::Tecla(Tecla::Tab { atras: true }), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.filtro), Filtro::Todo);

    mandar(&escenario, Evento::Tecla(Tecla::Tab { atras: true }), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.filtro), Filtro::Archivos);
    mandar(&escenario, Evento::Tecla(Tecla::Texto("simple".into())), cx).await;
    let (pantalla, afuera) = cx.read_entity(&escenario.panel, |panel, _| (panel.pantalla(), panel.afuera));
    assert_eq!((pantalla, afuera), (Pantalla::SinResultados, 1));

    mandar(&escenario, Evento::Tecla(Tecla::Enter { sin_formato: false }), cx).await;
    let (filtro, fichas) = cx.read_entity(&escenario.panel, |panel, _| (panel.filtro, panel.fichas.len()));
    assert_eq!((filtro, fichas), (Filtro::Todo, 1));

    mandar(&escenario, Evento::Tecla(Tecla::VaciarBusqueda), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.fichas.len()), 3);

    mandar(&escenario, Evento::Tecla(Tecla::Texto("plano".into())), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Escape), cx).await;
    assert!(!escenario.entorno.visible());
}

#[gpui_kit::test]
async fn teclado_en_ver_menu_y_pregunta(cx: &mut TestAppContext) {
    let escenario = montar(
        "modos",
        |ruta| {
            let mut historial = Historial::abrir(ruta).expect("abrir");
            historial.guardar(&[formato_texto("primero")], "primero", None).expect("g1");
            historial.guardar(&[formato_texto("segundo")], "segundo", None).expect("g2");
            historial.guardar(&[formato_texto("tercero")], "tercero", None).expect("g3");
        },
        cx,
    )
    .await;

    mandar(&escenario, Evento::Alternar, cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Derecha), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.ver.is_some()));
    mandar(&escenario, Evento::Tecla(Tecla::Texto("abc".into())), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.busqueda.is_empty()));
    mandar(&escenario, Evento::Tecla(Tecla::Abajo), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.posicion_elegida()), Some(1));
    mandar(&escenario, Evento::Tecla(Tecla::Escape), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.ver.is_none()));
    assert!(escenario.entorno.visible());

    mandar(&escenario, Evento::Tecla(Tecla::Menu), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.hay_menu()));
    mandar(&escenario, Evento::Tecla(Tecla::Texto("xyz".into())), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Suprimir), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.fichas.len()), 3);
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.busqueda.is_empty()));
    mandar(&escenario, Evento::Tecla(Tecla::Escape), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| !panel.hay_menu()));

    mandar(&escenario, Evento::Tecla(Tecla::Fijar), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::BorrarHistorial), cx).await;
    let abierto = cx
        .update_window(escenario.ventana, |_, window, cx| window.has_active_dialog(cx))
        .expect("dialogo");
    assert!(abierto);
    mandar(&escenario, Evento::Tecla(Tecla::Enter { sin_formato: false }), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.fichas.len()), 3);

    mandar(&escenario, Evento::Tecla(Tecla::BorrarHistorial), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Tab { atras: false }), cx).await;
    mandar(&escenario, Evento::Tecla(Tecla::Enter { sin_formato: false }), cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.fichas.len()), 1);
}

#[gpui_kit::test]
async fn historial_ilegible_se_recupera_con_enter(cx: &mut TestAppContext) {
    let escenario = montar(
        "ilegible",
        |ruta| {
            std::fs::write(ruta, b"esto no es sqlite").expect("escribir basura");
        },
        cx,
    )
    .await;

    mandar(&escenario, Evento::Alternar, cx).await;
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.pantalla()), Pantalla::Ilegible);
    mandar(&escenario, Evento::Tecla(Tecla::Texto("hola".into())), cx).await;
    assert!(cx.read_entity(&escenario.panel, |panel, _| panel.busqueda.is_empty()));

    std::fs::remove_file(&escenario.ruta).expect("limpiar archivo roto");
    mandar(&escenario, Evento::Tecla(Tecla::Enter { sin_formato: false }), cx).await;
    assert_eq!(escenario.entorno.reintentos(), 1);
    assert_eq!(cx.read_entity(&escenario.panel, |panel, _| panel.pantalla()), Pantalla::PrimeraVez);
}
