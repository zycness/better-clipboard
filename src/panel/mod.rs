use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_channel::Receiver;
use gpui_kit::component::{ActiveTheme as _, VirtualListScrollHandle, WindowExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, FocusHandle, Image, InteractiveElement as _, IntoElement, KeyUpEvent, Keystroke,
    MouseMoveEvent, ParentElement as _, Pixels, PlatformInput, Point, Rems, Render, Size,
    Styled as _, Task, Window, deferred, div, rems, size,
};

use crate::eventos::{Evento, MotivoSinGuardar};
use crate::historial::{Ficha, Filtro, Historial, Tipo};
use crate::textos::Reloj;
use crate::{nucleo, registro, teclado, ventana};

mod acciones;
mod fila;
mod lista;
mod menus;
mod pie;
#[cfg(test)]
mod pruebas;
mod teclas;
mod ver;

use menus::MenuAbierto;
use ver::Ver;

const ALTO_DE_FILA: Rems = rems(2.75);
const ALTO_DE_FILA_CON_IMAGEN: Rems = rems(3.5);
const RELLENO_SOBRE_LA_LISTA: Rems = rems(0.25);
const DURACION_DEL_AVISO_DE_BORRADO: Duration = Duration::from_secs(8);
const DURACION_DEL_DESLIZAMIENTO: Duration = Duration::from_millis(150);
const PASO_DEL_RELOJ: Duration = Duration::from_secs(60);
const CAPA_DEL_TELON: usize = 0;
const CAPA_DEL_MENU: usize = 1;

pub trait Entorno: 'static {
    fn visible(&self) -> bool;
    fn mostrar(&self);
    fn ocultar(&self);
    fn pedir_pegado(&self, id: i64, sin_formato: bool);
    fn reintentar_historial(&self);
}

pub struct Windows;

impl Entorno for Windows {
    fn visible(&self) -> bool {
        ventana::visible()
    }

    fn mostrar(&self) {
        ventana::mostrar();
    }

    fn ocultar(&self) {
        ventana::ocultar();
    }

    fn pedir_pegado(&self, id: i64, sin_formato: bool) {
        nucleo::pedir_pegado(id, sin_formato);
    }

    fn reintentar_historial(&self) {
        nucleo::reintentar_historial();
    }
}

enum Paso {
    Nada,
    Mostrar,
    Reenviar(Reenvio),
}

struct Reenvio {
    tecla: &'static str,
    con_subida: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pantalla {
    Ilegible,
    PrimeraVez,
    SinResultados,
    NadaFijado,
    FiltroVacio,
    Lista,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FalloEnPie {
    Pegar,
    BorrarHistorial,
}

#[derive(Clone, Copy)]
enum AccionDeVacio {
    BuscarEnTodo,
    BorrarLaBusqueda,
    VerTodo,
    Reintentar,
    AbrirLaCarpeta,
}

enum Raton {
    Quieto(Option<Point<Pixels>>),
    Movido,
}

struct MiniaturaCargada {
    imagen: Arc<Image>,
    ancho: u32,
    alto: u32,
}

struct Deslizamiento {
    desde: usize,
    salto: Pixels,
    inicio: Instant,
    serie: usize,
}

pub struct Inicio {
    pub ruta: PathBuf,
    pub eventos: Receiver<Evento>,
    pub entorno: Rc<dyn Entorno>,
}

pub struct Panel {
    ruta: PathBuf,
    entorno: Rc<dyn Entorno>,
    historial: Option<Historial>,
    fichas: Vec<Ficha>,
    altos: Rc<Vec<Size<Pixels>>>,
    letra_base: Pixels,
    afuera: usize,
    filtro: Filtro,
    busqueda: String,
    elegida: Option<i64>,
    ctrl: bool,
    ver: Option<Ver>,
    menu: Option<MenuAbierto>,
    aviso_de_copia: Option<MotivoSinGuardar>,
    fallo: Option<FalloEnPie>,
    recien_borrado: Option<Task<()>>,
    raton: Raton,
    bajo_el_mouse: Option<i64>,
    miniaturas: HashMap<i64, Option<MiniaturaCargada>>,
    desplazamiento: VirtualListScrollHandle,
    deslizamiento: Option<Deslizamiento>,
    deslizamientos: usize,
    reloj: Reloj,
    foco: FocusHandle,
    minutero: Option<Task<()>>,
    _escucha: Task<()>,
}

fn abrir_historial(ruta: &Path) -> Option<Historial> {
    Historial::abrir(ruta)
        .inspect_err(|error| registro::anotar(format!("no se pudo abrir el historial: {error}")))
        .ok()
}

fn reenviar(reenvio: Reenvio, window: &mut Window, cx: &mut App) {
    let Ok(tecla) = Keystroke::parse(reenvio.tecla) else {
        return;
    };
    window.dispatch_keystroke(tecla.clone(), cx);
    if reenvio.con_subida {
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: tecla }), cx);
    }
}

impl Panel {
    pub fn new(inicio: Inicio, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Inicio { ruta, eventos, entorno } = inicio;
        let foco = cx.focus_handle();
        foco.focus(window, cx);
        let entorno_bucle = entorno.clone();
        let escucha = cx.spawn_in(window, async move |panel, cx| {
            while let Ok(evento) = eventos.recv().await {
                let atendido =
                    panel.update_in(cx, |panel, window, cx| panel.atender(evento, window, cx));
                match atendido {
                    Ok(Paso::Nada) => {}
                    Ok(Paso::Mostrar) => entorno_bucle.mostrar(),
                    Ok(Paso::Reenviar(reenvio)) => {
                        let _ = cx.update(|window, cx| reenviar(reenvio, window, cx));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            historial: abrir_historial(&ruta),
            ruta,
            entorno,
            fichas: Vec::new(),
            altos: Rc::new(Vec::new()),
            letra_base: Pixels::ZERO,
            afuera: 0,
            filtro: Filtro::Todo,
            busqueda: String::new(),
            elegida: None,
            ctrl: false,
            ver: None,
            menu: None,
            aviso_de_copia: None,
            fallo: None,
            recien_borrado: None,
            raton: Raton::Quieto(None),
            bajo_el_mouse: None,
            miniaturas: HashMap::new(),
            desplazamiento: VirtualListScrollHandle::new(),
            deslizamiento: None,
            deslizamientos: 0,
            reloj: Reloj::ahora(),
            foco,
            minutero: None,
            _escucha: escucha,
        }
    }

    fn atender_aviso(&mut self, evento: Evento, cx: &mut Context<Self>) {
        match evento {
            Evento::Ctrl(apretada) => self.ctrl = apretada,
            Evento::HistorialCambio => {
                self.aviso_de_copia = None;
                if self.entorno.visible() {
                    self.recargar();
                    self.acomodar_ver(cx);
                }
            }
            Evento::MiniaturaLista(id) => {
                if !matches!(self.miniaturas.get(&id), Some(None)) {
                    return;
                }
                self.miniaturas.remove(&id);
            }
            Evento::CopiaSinGuardar(motivo) => self.aviso_de_copia = Some(motivo),
            Evento::FalloAlPegar => {
                self.fallo = Some(FalloEnPie::Pegar);
                teclado::seguir_abierto();
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn sincronizar_cierre(&self, en_dialogo: bool) {
        let en_capa_alta = en_dialogo || self.hay_menu();
        ventana::marcar_cierre(ventana::CierrePorTecla {
            escape: !en_capa_alta && self.ver.is_none(),
            enter: !en_capa_alta
                && self.fallo.is_none()
                && (self.ver.is_some() || self.pantalla() == Pantalla::Lista),
        });
    }

    fn atender(&mut self, evento: Evento, window: &mut Window, cx: &mut Context<Self>) -> Paso {
        let paso = match evento {
            Evento::Alternar if self.entorno.visible() => {
                self.ocultar(window, cx);
                return Paso::Nada;
            }
            Evento::Alternar => {
                self.preparar(cx);
                return Paso::Mostrar;
            }
            Evento::Cerrar | Evento::Pegado => {
                self.ocultar(window, cx);
                return Paso::Nada;
            }
            Evento::Tecla(tecla) if self.entorno.visible() => self.tecla(tecla, window, cx),
            Evento::Tecla(_) => Paso::Nada,
            otro => {
                self.atender_aviso(otro, cx);
                Paso::Nada
            }
        };
        if self.entorno.visible() {
            self.sincronizar_cierre(window.has_active_dialog(cx));
        }
        paso
    }

    fn preparar(&mut self, cx: &mut Context<Self>) {
        self.filtro = Filtro::Todo;
        self.busqueda.clear();
        self.ctrl = false;
        self.fallo = None;
        self.recien_borrado = None;
        self.deslizamiento = None;
        self.raton = Raton::Quieto(None);
        self.bajo_el_mouse = None;
        self.reloj = Reloj::ahora();
        self.recargar();
        self.al_principio();
        self.sincronizar_cierre(false);
        self.minutero = Some(cx.spawn(async move |panel, cx| {
            loop {
                cx.background_executor().timer(PASO_DEL_RELOJ).await;
                let sigue = panel.update(cx, |panel, cx| {
                    panel.reloj = Reloj::ahora();
                    cx.notify();
                });
                if sigue.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn ocultar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.entorno.visible() {
            return;
        }
        self.menu = None;
        window.close_all_dialogs(cx);
        self.cerrar_ver(cx);
        if let Some(historial) = &self.historial
            && let Err(error) = historial.purgar_borrados()
        {
            registro::anotar(format!("no se pudieron purgar los borrados: {error}"));
        }
        self.soltar_miniaturas(cx);
        self.minutero = None;
        self.recien_borrado = None;
        self.deslizamiento = None;
        self.ctrl = false;
        self.bajo_el_mouse = None;
        self.foco.focus(window, cx);
        ventana::marcar_cierre(ventana::CierrePorTecla::default());
        self.entorno.ocultar();
        cx.notify();
    }

    pub fn soltar_historial(&mut self) {
        self.historial = None;
    }

    pub fn reabrir_historial(&mut self) {
        self.historial = abrir_historial(&self.ruta);
    }

    fn medir_filas(&mut self) {
        let alto = ALTO_DE_FILA.to_pixels(self.letra_base);
        let alto_con_imagen = ALTO_DE_FILA_CON_IMAGEN.to_pixels(self.letra_base);
        let altos = self.fichas.iter().map(|ficha| match ficha.tipo {
            Tipo::Imagen => size(Pixels::ZERO, alto_con_imagen),
            _ => size(Pixels::ZERO, alto),
        });
        self.altos = Rc::new(altos.collect());
    }

    fn seguir_la_letra_base(&mut self, window: &Window) {
        if self.letra_base != window.rem_size() {
            self.letra_base = window.rem_size();
            self.medir_filas();
        }
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.seguir_la_letra_base(window);
        let pantalla = self.pantalla();
        self.sincronizar_cierre(window.has_active_dialog(cx));
        let contenido = if self.ver.is_some() {
            self.render_ver(window, cx)
        } else {
            self.render_historial(pantalla, cx)
        };
        let tema = cx.theme();
        v_flex()
            .id("panel")
            .track_focus(&self.foco)
            .relative()
            .size_full()
            .cursor_default()
            .bg(tema.background)
            .text_color(tema.foreground)
            .on_mouse_move(cx.listener(|panel, evento: &MouseMoveEvent, _, cx| {
                panel.mover_raton(evento.position, cx);
            }))
            .child(contenido)
            .when(self.menu.is_some(), |panel| {
                panel.child(
                    deferred(div().absolute().inset_0().occlude()).with_priority(CAPA_DEL_TELON),
                )
            })
    }
}
