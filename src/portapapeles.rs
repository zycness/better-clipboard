use std::ffi::c_void;
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{Result, w};

const INTENTOS_DE_APERTURA: u32 = 10;
const ESPERA_ENTRE_INTENTOS: Duration = Duration::from_millis(10);

struct Abierto;

impl Abierto {
    fn abrir(ventana: HWND) -> Result<Self> {
        let mut intento = 1;
        loop {
            // SAFETY: OpenClipboard valida la ventana; el cierre queda a cargo del Drop de `Abierto`.
            match unsafe { OpenClipboard(Some(ventana)) } {
                Ok(()) => return Ok(Self),
                Err(error) if intento == INTENTOS_DE_APERTURA => return Err(error),
                Err(_) => {
                    intento += 1;
                    sleep(ESPERA_ENTRE_INTENTOS);
                }
            }
        }
    }
}

impl Drop for Abierto {
    fn drop(&mut self) {
        // SAFETY: `Abierto` solo existe si este hilo abrió el portapapeles.
        let _ = unsafe { CloseClipboard() };
    }
}

fn con_memoria<T>(
    _abierto: &Abierto,
    dato: HANDLE,
    leer: impl FnOnce(*const c_void, usize) -> T,
) -> Option<T> {
    let memoria = HGLOBAL(dato.0);
    // SAFETY: `dato` salió de GetClipboardData con el portapapeles abierto, así que es un HGLOBAL vivo; se desbloquea antes de volver.
    unsafe {
        let puntero = GlobalLock(memoria);
        if puntero.is_null() {
            return None;
        }
        let resultado = leer(puntero, GlobalSize(memoria));
        let _ = GlobalUnlock(memoria);
        Some(resultado)
    }
}

fn excluido_del_historial(abierto: &Abierto) -> bool {
    // SAFETY: los nombres de formato son literales terminados en nulo y el portapapeles está abierto por `abierto`.
    let pedido = unsafe {
        let excluir = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(excluir).is_ok() {
            return true;
        }
        GetClipboardData(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")))
    };
    let Ok(dato) = pedido else {
        return false;
    };
    con_memoria(abierto, dato, |puntero, bytes| {
        // SAFETY: se lee un u32 solo si el bloque tiene al menos ese tamaño.
        bytes >= size_of::<u32>() && unsafe { puntero.cast::<u32>().read_unaligned() } == 0
    }) == Some(true)
}

pub fn leer_texto(ventana: HWND) -> Result<Option<String>> {
    let abierto = Abierto::abrir(ventana)?;
    if excluido_del_historial(&abierto) {
        return Ok(None);
    }
    // SAFETY: el portapapeles está abierto por `abierto`.
    let Ok(dato) = (unsafe { GetClipboardData(CF_UNICODETEXT.0.into()) }) else {
        return Ok(None);
    };
    Ok(con_memoria(&abierto, dato, |puntero, bytes| {
        // SAFETY: el bloque mide `bytes` y los HGLOBAL están alineados para u16.
        let unidades = unsafe { std::slice::from_raw_parts(puntero.cast::<u16>(), bytes / 2) };
        let largo = unidades.iter().position(|&unidad| unidad == 0).unwrap_or(unidades.len());
        String::from_utf16_lossy(&unidades[..largo])
    }))
}

pub fn escribir_texto(ventana: HWND, texto: &str) -> Result<()> {
    let unidades: Vec<u16> = texto.encode_utf16().chain([0]).collect();
    let _abierto = Abierto::abrir(ventana)?;
    // SAFETY: el bloque se reserva con el tamaño exacto de `unidades`, se copia dentro de ese tamaño y pasa a ser del sistema solo si SetClipboardData lo acepta; si no, se libera.
    unsafe {
        EmptyClipboard()?;
        let memoria = GlobalAlloc(GMEM_MOVEABLE, unidades.len() * 2)?;
        let puntero = GlobalLock(memoria);
        if puntero.is_null() {
            let error = windows::core::Error::from_win32();
            let _ = GlobalFree(Some(memoria));
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(unidades.as_ptr(), puntero.cast::<u16>(), unidades.len());
        let _ = GlobalUnlock(memoria);
        if let Err(error) = SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memoria.0))) {
            let _ = GlobalFree(Some(memoria));
            return Err(error);
        }
    }
    Ok(())
}
