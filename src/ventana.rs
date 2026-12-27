use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GUITHREADINFO, GWL_EXSTYLE, GWLP_WNDPROC, GetCursorPos,
    GetForegroundWindow, GetGUIThreadInfo, WNDPROC,
    USER_DEFAULT_SCREEN_DPI,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, MA_NOACTIVATE,
    SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_MOUSEACTIVATE, WS_EX_NOACTIVATE,
};

use crate::constantes::{ALTO_DEL_PANEL, ANCHO_DEL_PANEL};

const SEPARACION_AL_SUBIR: f32 = 8.0;

struct Lugar {
    x: i32,
    y: i32,
    ancho: i32,
    alto: i32,
}

struct Ancla {
    x: i32,
    arriba: i32,
    abajo: i32,
}

static PANEL: AtomicIsize = AtomicIsize::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(false);
static PROCESO_ORIGINAL: AtomicIsize = AtomicIsize::new(0);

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
}

pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

fn rectangulo() -> RECT {
    let mut rectangulo = RECT::default();
    // SAFETY: el puntero es a una variable local viva y la API valida la ventana.
    let _ = unsafe { GetWindowRect(panel(), &mut rectangulo) };
    rectangulo
}

pub fn contiene(punto: POINT) -> bool {
    let borde = rectangulo();
    (borde.left..borde.right).contains(&punto.x) && (borde.top..borde.bottom).contains(&punto.y)
}

fn ancla() -> Ancla {
    let mut hilo = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let mut punto = POINT::default();
    // SAFETY: los punteros son a variables locales vivas y las ventanas consultadas las valida la API.
    unsafe {
        let duenio = GetWindowThreadProcessId(GetForegroundWindow(), None);
        if GetGUIThreadInfo(duenio, &mut hilo).is_ok() && !hilo.hwndCaret.is_invalid() {
            punto = POINT { x: hilo.rcCaret.left, y: hilo.rcCaret.top };
            if ClientToScreen(hilo.hwndCaret, &mut punto).as_bool() {
                let alto = hilo.rcCaret.bottom - hilo.rcCaret.top;
                return Ancla { x: punto.x, arriba: punto.y, abajo: punto.y + alto };
            }
        }
        let _ = GetCursorPos(&mut punto);
    }
    Ancla { x: punto.x, arriba: punto.y, abajo: punto.y }
}

fn lugar() -> Lugar {
    let ancla = ancla();
    let debajo = POINT { x: ancla.x, y: ancla.abajo };
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: el puntero es a una variable local viva con su tamaño informado y la API valida la ventana.
    let (hallado, puntos_por_pulgada) = unsafe {
        let monitor_cercano = MonitorFromPoint(debajo, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(monitor_cercano, &mut monitor), GetDpiForWindow(panel()))
    };
    let escala = puntos_por_pulgada as f32 / USER_DEFAULT_SCREEN_DPI as f32;
    let en_pixeles = |medida: f32| (medida * escala).round() as i32;
    let (ancho, alto) = (en_pixeles(ANCHO_DEL_PANEL), en_pixeles(ALTO_DEL_PANEL));
    if !hallado.as_bool() {
        return Lugar { x: debajo.x, y: debajo.y, ancho, alto };
    }
    let area = monitor.rcWork;
    let x = ancla.x.min(area.right - ancho).max(area.left);
    let y = if ancla.abajo + alto > area.bottom {
        ancla.arriba - en_pixeles(SEPARACION_AL_SUBIR) - alto
    } else {
        ancla.abajo
    };
    Lugar { x, y: y.max(area.top), ancho, alto }
}

pub fn mostrar() {
    let Lugar { x, y, ancho, alto } = lugar();
    let modo = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: la API valida la ventana; no recibe punteros.
    let _ = unsafe { SetWindowPos(panel(), Some(HWND_TOPMOST), x, y, ancho, alto, modo) };
    VISIBLE.store(true, Ordering::Relaxed);
}

pub fn ocultar() {
    VISIBLE.store(false, Ordering::Relaxed);
    // SAFETY: la API valida la ventana; no recibe punteros.
    let _ = unsafe { ShowWindow(panel(), SW_HIDE) };
}
