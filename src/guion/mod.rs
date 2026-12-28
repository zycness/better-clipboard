mod constantes;
pub(crate) mod sembrar;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    AnyWindowHandle, AsyncApp, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, Window, point, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW,
    WS_EX_TOOLWINDOW,
};

use crate::eventos::{Evento, MotivoSinGuardar, Tecla, emitir};
use crate::panel::{Entorno, Panel};
use crate::temporal::CarpetaTemporal;
use crate::ventana;

const PW_CLIENTE_COMPLETO: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(3);

pub struct EntornoGuion;

impl Entorno for EntornoGuion {
    fn visible(&self) -> bool {
        ventana::visible()
    }

    fn mostrar(&self) {
        ventana::mostrar();
    }

    fn ocultar(&self) {
        ventana::ocultar();
    }

    fn pedir_pegado(&self, _id: i64, _sin_formato: bool) {}

    fn reintentar_historial(&self) {}
}

struct ContextoGuion {
    ruta_db: PathBuf,
    salida: PathBuf,
    ventana_gpui: AnyWindowHandle,
    panel: Entity<Panel>,
    hwnd: Option<HWND>,
}

fn manija(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).map(|manija| manija.as_raw()) {
        Ok(RawWindowHandle::Win32(nativa)) => Some(HWND(nativa.hwnd.get() as *mut _)),
        _ => None,
    }
}

pub fn ocultar_de_la_barra(window: &Window) {
    let Some(hwnd) = manija(window) else {
        return;
    };
    // SAFETY: `hwnd` es la ventana recién creada del panel en este mismo hilo.
    unsafe {
        let estilo = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, estilo | WS_EX_TOOLWINDOW.0 as isize);
    }
}

type TeclaDeGuion = (&'static str, fn() -> Tecla);
type EventoDeGuion = (&'static str, fn() -> Evento);

fn tecla_de(nombre: &str) -> Option<Tecla> {
    if let Ok(numero) = nombre.parse::<u8>()
        && (1..=9).contains(&numero)
    {
        return Some(Tecla::Numero(numero));
    }
    const MAPA: [TeclaDeGuion; 18] = [
        ("enter", || Tecla::Enter { sin_formato: false }),
        ("shift+enter", || Tecla::Enter { sin_formato: true }),
        ("arriba", || Tecla::Arriba),
        ("abajo", || Tecla::Abajo),
        ("repag", || Tecla::RePag),
        ("avpag", || Tecla::AvPag),
        ("inicio", || Tecla::Inicio),
        ("fin", || Tecla::Fin),
        ("tab", || Tecla::Tab { atras: false }),
        ("shift+tab", || Tecla::Tab { atras: true }),
        ("derecha", || Tecla::Derecha),
        ("izquierda", || Tecla::Izquierda),
        ("retroceso", || Tecla::Retroceso),
        ("vaciar", || Tecla::VaciarBusqueda),
        ("suprimir", || Tecla::Suprimir),
        ("deshacer", || Tecla::Deshacer),
        ("fijar", || Tecla::Fijar),
        ("menu", || Tecla::Menu),
    ];
    if let Some((_, crear)) = MAPA.iter().find(|(clave, _)| *clave == nombre) {
        return Some(crear());
    }
    match nombre {
        "borrar_historial" => Some(Tecla::BorrarHistorial),
        "escape" => Some(Tecla::Escape),
        _ => None,
    }
}

fn capturar(hwnd: HWND, salida: &Path) -> (bool, i32, i32, usize) {
    let mut cliente = RECT::default();
    // SAFETY: `cliente` es local y `hwnd` es la ventana viva del panel.
    let _ = unsafe { GetClientRect(hwnd, &mut cliente) };
    let (ancho, alto) = (cliente.right, cliente.bottom);
    if ancho <= 0 || alto <= 0 {
        return (false, ancho, alto, 0);
    }
    // SAFETY: los objetos GDI creados aquí se liberan antes de devolver.
    let (ok, bgra) = unsafe {
        let pantalla = GetDC(None);
        let dc = CreateCompatibleDC(Some(pantalla));
        let mapa = CreateCompatibleBitmap(pantalla, ancho, alto);
        let anterior = SelectObject(dc, mapa.into());
        let ok = PrintWindow(hwnd, dc, PW_CLIENTE_COMPLETO).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ancho,
                biHeight: -alto,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (ancho as usize) * (alto as usize) * 4];
        GetDIBits(dc, mapa, 0, alto as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        SelectObject(dc, anterior);
        let _ = DeleteObject(mapa.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, pantalla);
        (ok, bgra)
    };
    let mut rgba = Vec::with_capacity(bgra.len());
    let mut no_negros = 0usize;
    for pixel in bgra.as_chunks::<4>().0 {
        if pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0 {
            no_negros += 1;
        }
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    if let Some(imagen) = image::RgbaImage::from_raw(ancho as u32, alto as u32, rgba) {
        let _ = imagen.save(salida);
    }
    (ok, ancho, alto, no_negros)
}

fn mover_raton(ventana: AnyWindowHandle, x: f32, y: f32, cx: &mut AsyncApp) {
    let _ = ventana.update(cx, |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(x), px(y)),
                pressed_button: None,
                modifiers: Modifiers::default(),
            }),
            cx,
        );
    });
}

fn clic_en(ventana: AnyWindowHandle, coords: &str, cx: &mut AsyncApp) {
    let mut partes = coords.split_whitespace();
    let (Some(x), Some(y)) = (
        partes.next().and_then(|v| v.parse::<f32>().ok()),
        partes.next().and_then(|v| v.parse::<f32>().ok()),
    ) else {
        return;
    };
    let pos = point(px(x), px(y));
    mover_raton(ventana, x, y, cx);
    let _ = ventana.update(cx, |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    });
    mover_raton(ventana, 0., 0., cx);
}

fn despachar_evento(argumento: &str) {
    const EVENTOS: [EventoDeGuion; 9] = [
        ("alternar", || Evento::Alternar),
        ("cerrar", || Evento::Cerrar),
        ("historial", || Evento::HistorialCambio),
        ("fallo_pegar", || Evento::FalloAlPegar),
        ("ctrl si", || Evento::Ctrl(true)),
        ("ctrl no", || Evento::Ctrl(false)),
        ("copia grande", || Evento::CopiaSinGuardar(MotivoSinGuardar::MuyGrande)),
        ("copia excluida", || Evento::CopiaSinGuardar(MotivoSinGuardar::Excluida)),
        ("copia ilegible", || Evento::CopiaSinGuardar(MotivoSinGuardar::Ilegible)),
    ];
    if let Some((_, crear)) = EVENTOS.iter().find(|(clave, _)| *clave == argumento) {
        emitir(crear());
    }
}

fn cambiar_tema(modo: &str, cx: &mut AsyncApp) {
    let tema = match modo {
        "oscuro" => ThemeMode::Dark,
        "claro" => ThemeMode::Light,
        _ => return,
    };
    cx.update(|cx| Theme::change(tema, None, cx));
}

fn guardar_captura(contexto: &ContextoGuion, nombre: &str) {
    let Some(hwnd) = contexto.hwnd else {
        return;
    };
    let ruta = contexto.salida.join(format!("{nombre}.png"));
    let (ok, ancho, alto, no_negros) = capturar(hwnd, &ruta);
    let total = (ancho.max(0) as usize) * (alto.max(0) as usize);
    println!("captura {nombre}: ok={ok} {ancho}x{alto} pixeles={no_negros}/{total}");
}

fn ejecutar_entrada(orden: &str, argumento: &str, contexto: &ContextoGuion, cx: &mut AsyncApp) -> bool {
    match orden {
        "evento" => despachar_evento(argumento),
        "tecla" => {
            if let Some(tecla) = tecla_de(argumento) {
                emitir(Evento::Tecla(tecla));
            }
        }
        "texto" => emitir(Evento::Tecla(Tecla::Texto(argumento.to_owned()))),
        "clic" => clic_en(contexto.ventana_gpui, argumento, cx),
        _ => return false,
    }
    true
}

async fn ejecutar_paso(linea: &str, contexto: &mut ContextoGuion, cx: &mut AsyncApp) {
    let (orden, argumento) = linea.split_once(' ').map_or((linea, ""), |(a, b)| (a, b.trim()));
    if ejecutar_entrada(orden, argumento, contexto, cx) {
        return;
    }
    match orden {
        "salida" => {
            contexto.salida = PathBuf::from(argumento);
            let _ = std::fs::create_dir_all(&contexto.salida);
        }
        "tema" => cambiar_tema(argumento, cx),
        "sembrar" => {
            contexto.panel.update(cx, |panel, _| panel.soltar_historial());
            sembrar::sembrar(&contexto.ruta_db, argumento);
            contexto.panel.update(cx, |panel, _| panel.reabrir_historial());
        }
        "esperar" => {
            if let Ok(ms) = argumento.parse::<u64>() {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
            }
        }
        "captura" => guardar_captura(contexto, argumento),
        _ => println!("guion: orden desconocida: {linea}"),
    }
}

pub struct Parametros {
    pub archivo: PathBuf,
    pub ruta_db: PathBuf,
    pub temporal: Option<CarpetaTemporal>,
    pub ventana_gpui: AnyWindowHandle,
    pub panel: Entity<Panel>,
}

pub async fn correr(parametros: Parametros, cx: &mut AsyncApp) {
    let Parametros { archivo, ruta_db, temporal, ventana_gpui, panel } = parametros;
    // SAFETY: GetForegroundWindow no recibe punteros ni tiene precondiciones.
    let frente_antes = unsafe { GetForegroundWindow().0 as isize };
    let hwnd = ventana_gpui.update(cx, |_, window, _| manija(window)).ok().flatten();
    let salida = archivo.parent().unwrap_or_else(|| Path::new(".")).join("capturas");
    let _ = std::fs::create_dir_all(&salida);
    let mut contexto = ContextoGuion { ruta_db, salida, ventana_gpui, panel, hwnd };
    if let Ok(contenido) = std::fs::read_to_string(&archivo) {
        for linea in contenido.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            ejecutar_paso(linea, &mut contexto, cx).await;
            cx.background_executor().timer(Duration::from_millis(40)).await;
        }
    } else {
        println!("guion: no se pudo leer {}", archivo.display());
    }
    ventana::ocultar();
    contexto.panel.update(cx, |panel, _| panel.soltar_historial());
    drop(temporal);
    // SAFETY: GetForegroundWindow no recibe punteros ni tiene precondiciones.
    let frente_despues = unsafe { GetForegroundWindow().0 as isize };
    println!("guion terminado: foco_intacto={}", frente_antes == frente_despues);
    cx.update(|cx| cx.quit());
}
