use std::ptr;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextPattern2, IUIAutomationTextRange, TextUnit_Character, UIA_TextPattern2Id,
    UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
};
use windows::core::BOOL;

const TOPE_DE_ACCESIBILIDAD: Duration = Duration::from_millis(50);
const MEDIDAS_POR_RECTANGULO: usize = 4;

type Pedido = Sender<Option<RECT>>;

static OCUPADO: AtomicBool = AtomicBool::new(true);
static CONSULTAS: LazyLock<Sender<Pedido>> = LazyLock::new(lanzar);

fn lanzar() -> Sender<Pedido> {
    let (consultas, pedidos) = mpsc::channel();
    thread::spawn(move || atender(pedidos));
    consultas
}

fn atender(pedidos: Receiver<Pedido>) {
    // SAFETY: CoInitializeEx no recibe punteros y se llama una vez en este hilo, que es propio.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }
    // SAFETY: COM ya está inicializado en este hilo y el identificador de clase es una constante viva.
    let creada: windows::core::Result<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
    if let Ok(automatizacion) = creada {
        OCUPADO.store(false, Ordering::Release);
        for respuesta in pedidos {
            let _ = respuesta.send(por_accesibilidad(&automatizacion));
            OCUPADO.store(false, Ordering::Release);
        }
    }
    // SAFETY: empareja el CoInitializeEx de este mismo hilo, ya sin objetos COM vivos.
    unsafe { CoUninitialize() };
}

fn rango_del_cursor(elemento: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    // SAFETY: `elemento` es una interfaz COM viva de este hilo y `activo` es una variable local que vive durante la llamada.
    unsafe {
        let moderno = elemento.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id);
        if let Ok(texto) = moderno {
            let mut activo = BOOL::default();
            if let Ok(rango) = texto.GetCaretRange(&mut activo) {
                return Some(rango);
            }
        }
        let texto =
            elemento.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        let seleccion = texto.GetSelection().ok()?;
        if seleccion.Length().ok()? < 1 {
            return None;
        }
        seleccion.GetElement(0).ok()
    }
}

fn leer_rectangulo(arreglo: *const SAFEARRAY) -> Option<RECT> {
    // SAFETY: `arreglo` es un SAFEARRAY de doubles recién devuelto por UI Automation; se leen cuatro valores solo después de comprobar que los tiene y con los datos bloqueados.
    let medidas = unsafe {
        let cantidad = SafeArrayGetUBound(arreglo, 1).ok()? - SafeArrayGetLBound(arreglo, 1).ok()? + 1;
        if cantidad < MEDIDAS_POR_RECTANGULO as i32 {
            return None;
        }
        let mut datos = ptr::null_mut();
        SafeArrayAccessData(arreglo, &mut datos).ok()?;
        let mut medidas = [0f64; MEDIDAS_POR_RECTANGULO];
        ptr::copy_nonoverlapping(datos as *const f64, medidas.as_mut_ptr(), MEDIDAS_POR_RECTANGULO);
        let _ = SafeArrayUnaccessData(arreglo);
        medidas
    };
    let [x, y, ancho, alto] = medidas;
    if alto < 1.0 {
        return None;
    }
    Some(RECT {
        left: x.round() as i32,
        top: y.round() as i32,
        right: (x + ancho).round() as i32,
        bottom: (y + alto).round() as i32,
    })
}

fn primer_rectangulo(rango: &IUIAutomationTextRange) -> Option<RECT> {
    // SAFETY: `rango` es una interfaz COM viva de este hilo.
    let arreglo = unsafe { rango.GetBoundingRectangles() }.ok()?;
    if arreglo.is_null() {
        return None;
    }
    let rectangulo = leer_rectangulo(arreglo);
    // SAFETY: el arreglo lo entregó UI Automation a este llamador, que es su dueño, y ya no se usa.
    let _ = unsafe { SafeArrayDestroy(arreglo) };
    rectangulo
}

fn por_accesibilidad(automatizacion: &IUIAutomation) -> Option<RECT> {
    // SAFETY: `automatizacion` es una interfaz COM viva creada en este mismo hilo.
    let elemento = unsafe { automatizacion.GetFocusedElement() }.ok()?;
    let rango = rango_del_cursor(&elemento)?;
    if let Some(rectangulo) = primer_rectangulo(&rango) {
        return Some(rectangulo);
    }
    // SAFETY: `rango` es una interfaz COM viva de este hilo.
    unsafe { rango.ExpandToEnclosingUnit(TextUnit_Character) }.ok()?;
    let letra = primer_rectangulo(&rango)?;
    Some(RECT { right: letra.left, ..letra })
}

fn con_tope() -> Option<RECT> {
    let consultas = &*CONSULTAS;
    if OCUPADO.swap(true, Ordering::AcqRel) {
        return None;
    }
    let (respuesta, espera) = mpsc::channel();
    if consultas.send(respuesta).is_err() {
        return None;
    }
    espera.recv_timeout(TOPE_DE_ACCESIBILIDAD).ok().flatten()
}

fn del_hilo_activo() -> Option<RECT> {
    let mut hilo = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: los punteros son a variables locales vivas y las ventanas consultadas las valida la API.
    unsafe {
        let duenio = GetWindowThreadProcessId(GetForegroundWindow(), None);
        GetGUIThreadInfo(duenio, &mut hilo).ok()?;
        let cursor = hilo.rcCaret;
        if hilo.hwndCaret.is_invalid() || cursor.bottom <= cursor.top {
            return None;
        }
        let mut inicio = POINT { x: cursor.left, y: cursor.top };
        let mut fin = POINT { x: cursor.right, y: cursor.bottom };
        if !ClientToScreen(hilo.hwndCaret, &mut inicio).as_bool()
            || !ClientToScreen(hilo.hwndCaret, &mut fin).as_bool()
        {
            return None;
        }
        Some(RECT { left: inicio.x, top: inicio.y, right: fin.x, bottom: fin.y })
    }
}

pub fn preparar() {
    LazyLock::force(&CONSULTAS);
}

pub fn rectangulo() -> Option<RECT> {
    del_hilo_activo().or_else(con_tope)
}
