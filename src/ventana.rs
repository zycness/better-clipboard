use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GA_ROOT, GWL_EXSTYLE, GWLP_WNDPROC, GetAncestor, GetClientRect, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, MA_NOACTIVATE, SW_HIDE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, USER_DEFAULT_SCREEN_DPI, WM_MOUSEACTIVATE, WNDPROC, WS_EX_NOACTIVATE,
};

use crate::constantes::{ALTO_DEL_PANEL, ANCHO_DEL_PANEL};
use crate::cursor_de_texto;

const SEPARACION_DEL_CURSOR: f32 = 8.0;
const INTENTOS_DE_ACOMODO: usize = 3;
const COORDENADA_FUERA_DE_PANTALLA: i32 = -20_000;

#[derive(Default)]
struct Marco {
    izquierda: i32,
    arriba: i32,
    derecha: i32,
    abajo: i32,
}

#[derive(Clone, Copy, Default)]
pub struct CierrePorTecla {
    pub escape: bool,
    pub enter: bool,
}

static PANEL: AtomicIsize = AtomicIsize::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(false);
static ESCAPE_CIERRA: AtomicBool = AtomicBool::new(false);
static ENTER_CIERRA: AtomicBool = AtomicBool::new(false);
static FUERA_DE_PANTALLA: AtomicBool = AtomicBool::new(false);
static PROCESO_ORIGINAL: AtomicIsize = AtomicIsize::new(0);

pub fn trabajar_fuera_de_pantalla() {
    FUERA_DE_PANTALLA.store(true, Ordering::Relaxed);
}

fn panel() -> HWND {
    HWND(PANEL.load(Ordering::Relaxed) as *mut _)
}

unsafe extern "system" fn sin_activar(
    ventana: HWND,
    mensaje: u32,
    parametro: WPARAM,
    datos: LPARAM,
) -> LRESULT {
    if mensaje == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    // SAFETY: el valor guardado es el procedimiento de ventana que devolvió SetWindowLongPtrW para esta misma ventana, y WNDPROC tiene el tamaño de un puntero con el cero como None.
    unsafe {
        let original: WNDPROC = std::mem::transmute(PROCESO_ORIGINAL.load(Ordering::Relaxed));
        CallWindowProcW(original, ventana, mensaje, parametro, datos)
    }
}

pub fn adoptar(ventana: HWND) {
    PANEL.store(ventana.0 as isize, Ordering::Relaxed);
    // SAFETY: `ventana` es la ventana del panel recién creada en este mismo hilo y `sin_activar` es una función estática con la firma de WNDPROC que delega en el procedimiento reemplazado.
    unsafe {
        let estilo = GetWindowLongPtrW(ventana, GWL_EXSTYLE);
        SetWindowLongPtrW(ventana, GWL_EXSTYLE, estilo | WS_EX_NOACTIVATE.0 as isize);
        let propio = sin_activar as *const () as isize;
        let original = SetWindowLongPtrW(ventana, GWLP_WNDPROC, propio);
        PROCESO_ORIGINAL.store(original, Ordering::Relaxed);
    }
    cursor_de_texto::preparar();
}

pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

pub fn marcar_cierre(cierre: CierrePorTecla) {
    ESCAPE_CIERRA.store(cierre.escape, Ordering::Relaxed);
    ENTER_CIERRA.store(cierre.enter, Ordering::Relaxed);
}

pub fn cierre_por_tecla() -> CierrePorTecla {
    CierrePorTecla {
        escape: ESCAPE_CIERRA.load(Ordering::Relaxed),
        enter: ENTER_CIERRA.load(Ordering::Relaxed),
    }
}

fn borde() -> Option<RECT> {
    let mut borde = RECT::default();
    // SAFETY: el puntero es a una variable local viva y la API valida la ventana.
    unsafe { GetWindowRect(panel(), &mut borde) }.ok()?;
    Some(borde)
}

fn area_util() -> Option<RECT> {
    let mut interior = RECT::default();
    let mut origen = POINT::default();
    // SAFETY: los punteros son a variables locales vivas y la API valida la ventana.
    unsafe {
        GetClientRect(panel(), &mut interior).ok()?;
        if !ClientToScreen(panel(), &mut origen).as_bool() {
            return None;
        }
    }
    Some(RECT {
        left: origen.x,
        top: origen.y,
        right: origen.x + interior.right,
        bottom: origen.y + interior.bottom,
    })
}

fn marco() -> Marco {
    match (borde(), area_util()) {
        (Some(borde), Some(util)) => Marco {
            izquierda: util.left - borde.left,
            arriba: util.top - borde.top,
            derecha: borde.right - util.right,
            abajo: borde.bottom - util.bottom,
        },
        _ => Marco::default(),
    }
}

pub fn contiene(punto: POINT) -> bool {
    area_util().is_some_and(|util| {
        (util.left..util.right).contains(&punto.x) && (util.top..util.bottom).contains(&punto.y)
    })
}

pub fn es_el_panel(ventana: HWND) -> bool {
    let panel = panel();
    // SAFETY: GetAncestor valida la ventana recibida; no recibe punteros.
    ventana == panel || unsafe { GetAncestor(ventana, GA_ROOT) } == panel
}

fn ancla() -> RECT {
    cursor_de_texto::rectangulo().unwrap_or_else(|| {
        let mut mouse = POINT::default();
        // SAFETY: el puntero es a una variable local viva.
        let _ = unsafe { GetCursorPos(&mut mouse) };
        RECT { left: mouse.x, top: mouse.y, right: mouse.x, bottom: mouse.y }
    })
}

fn lugar() -> RECT {
    if FUERA_DE_PANTALLA.load(Ordering::Relaxed) {
        // SAFETY: GetDpiForWindow valida la ventana.
        let dpi = unsafe { GetDpiForWindow(panel()) };
        let dpi = if dpi == 0 { USER_DEFAULT_SCREEN_DPI } else { dpi };
        let escala = dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32;
        let ancho = (ANCHO_DEL_PANEL * escala).round() as i32;
        let alto = (ALTO_DEL_PANEL * escala).round() as i32;
        return RECT {
            left: COORDENADA_FUERA_DE_PANTALLA,
            top: COORDENADA_FUERA_DE_PANTALLA,
            right: COORDENADA_FUERA_DE_PANTALLA + ancho,
            bottom: COORDENADA_FUERA_DE_PANTALLA + alto,
        };
    }
    let ancla = ancla();
    let referencia = POINT { x: ancla.left, y: ancla.top };
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut puntos_por_pulgada, mut puntos_en_vertical) = (0u32, 0u32);
    // SAFETY: los punteros son a variables locales vivas, MONITORINFO lleva su tamaño informado y la API valida el monitor y la ventana.
    let hallado = unsafe {
        let cercano = MonitorFromPoint(referencia, MONITOR_DEFAULTTONEAREST);
        let medido = GetDpiForMonitor(
            cercano,
            MDT_EFFECTIVE_DPI,
            &mut puntos_por_pulgada,
            &mut puntos_en_vertical,
        );
        if medido.is_err() || puntos_por_pulgada == 0 {
            puntos_por_pulgada = GetDpiForWindow(panel());
        }
        GetMonitorInfoW(cercano, &mut monitor).as_bool()
    };
    if puntos_por_pulgada == 0 {
        puntos_por_pulgada = USER_DEFAULT_SCREEN_DPI;
    }
    let escala = puntos_por_pulgada as f32 / USER_DEFAULT_SCREEN_DPI as f32;
    let en_pixeles = |medida: f32| (medida * escala).round() as i32;
    let (ancho, alto) = (en_pixeles(ANCHO_DEL_PANEL), en_pixeles(ALTO_DEL_PANEL));
    let separacion = en_pixeles(SEPARACION_DEL_CURSOR);
    let debajo = ancla.bottom + separacion;
    if !hallado {
        return RECT { left: ancla.left, top: debajo, right: ancla.left + ancho, bottom: debajo + alto };
    }
    let area = monitor.rcWork;
    let encima = ancla.top - separacion - alto;
    let x = ancla.left.min(area.right - ancho).max(area.left);
    let y = if debajo + alto <= area.bottom {
        debajo
    } else if encima >= area.top {
        encima
    } else {
        (area.bottom - alto).max(area.top)
    };
    RECT { left: x, top: y, right: x + ancho, bottom: y + alto }
}

fn acomodar(util: RECT) {
    for _ in 0..INTENTOS_DE_ACOMODO {
        let marco = marco();
        let x = util.left - marco.izquierda;
        let y = util.top - marco.arriba;
        let ancho = util.right - util.left + marco.izquierda + marco.derecha;
        let alto = util.bottom - util.top + marco.arriba + marco.abajo;
        let modo = SWP_NOACTIVATE | SWP_NOZORDER;
        // SAFETY: la API valida la ventana; no recibe punteros.
        let _ = unsafe { SetWindowPos(panel(), None, x, y, ancho, alto, modo) };
        if area_util() == Some(util) {
            break;
        }
    }
}

pub fn mostrar() {
    acomodar(lugar());
    let modo = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    // SAFETY: la API valida la ventana; no recibe punteros.
    let _ = unsafe { SetWindowPos(panel(), Some(HWND_TOPMOST), 0, 0, 0, 0, modo) };
    VISIBLE.store(true, Ordering::Relaxed);
}

pub fn ocultar() {
    VISIBLE.store(false, Ordering::Relaxed);
    // SAFETY: la API valida la ventana; no recibe punteros.
    let _ = unsafe { ShowWindow(panel(), SW_HIDE) };
}
