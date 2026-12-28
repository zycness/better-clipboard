use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardOwner, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{
    CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT, CLIPBOARD_FORMAT,
};
use windows::core::{Error, HSTRING, Result, w};

use crate::constantes::{
    FORMATO_ARCHIVOS, FORMATO_DIB, FORMATO_DIBV5, FORMATO_HTML, FORMATO_PNG, FORMATO_RTF,
    FORMATO_TEXTO,
};

const INTENTOS_DE_APERTURA: u32 = 10;
const ESPERA_ENTRE_INTENTOS: Duration = Duration::from_millis(10);
const PLAZO_DE_ESCRITURA: Duration = Duration::from_millis(100);
const TOPE_POR_ITEM: usize = 64 * 1024 * 1024;
const LARGO_MAXIMO_DE_NOMBRE: usize = 64;

const ESTANDAR: [(CLIPBOARD_FORMAT, &str); 4] = [
    (CF_UNICODETEXT, FORMATO_TEXTO),
    (CF_HDROP, FORMATO_ARCHIVOS),
    (CF_DIBV5, FORMATO_DIBV5),
    (CF_DIB, FORMATO_DIB),
];
const REGISTRADOS: [&str; 3] = [FORMATO_HTML, FORMATO_RTF, FORMATO_PNG];

pub struct Formato {
    pub nombre: String,
    pub datos: Vec<u8>,
}

pub enum Lectura {
    SinContenido,
    Excluido,
    MuyGrande,
    Contenido(Vec<Formato>),
}

struct Abierto;

impl Abierto {
    fn intentar(ventana: HWND) -> Result<Self> {
        // SAFETY: OpenClipboard valida la ventana; el cierre queda a cargo del Drop de `Abierto`.
        unsafe { OpenClipboard(Some(ventana)) }?;
        Ok(Self)
    }

    fn abrir(ventana: HWND) -> Result<Self> {
        let mut intento = 1;
        loop {
            match Self::intentar(ventana) {
                Err(_) if intento < INTENTOS_DE_APERTURA => {
                    intento += 1;
                    sleep(ESPERA_ENTRE_INTENTOS);
                }
                resultado => return resultado,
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

fn con_memoria<T>(_abierto: &Abierto, dato: HANDLE, leer: impl FnOnce(&[u8]) -> T) -> Option<T> {
    let memoria = HGLOBAL(dato.0);
    // SAFETY: `dato` salió de GetClipboardData con el portapapeles abierto, así que es un HGLOBAL vivo de GlobalSize bytes; el slice no sobrevive al desbloqueo.
    unsafe {
        let puntero = GlobalLock(memoria);
        if puntero.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(puntero.cast::<u8>(), GlobalSize(memoria));
        let resultado = leer(bytes);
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
    con_memoria(abierto, dato, |bytes| bytes.get(..4) == Some(&[0; 4])) == Some(true)
}

fn nombre_guardable(formato: u32) -> Option<&'static str> {
    if let Some((_, nombre)) = ESTANDAR.iter().find(|(id, _)| u32::from(id.0) == formato) {
        return Some(nombre);
    }
    let mut nombre = [0u16; LARGO_MAXIMO_DE_NOMBRE];
    // SAFETY: el búfer es un arreglo local y la API recibe su largo por el slice.
    let largo = unsafe { GetClipboardFormatNameW(formato, &mut nombre) };
    let nombre = String::from_utf16_lossy(&nombre[..largo as usize]);
    REGISTRADOS.into_iter().find(|registrado| *registrado == nombre)
}

fn identificador(nombre: &str) -> u32 {
    if let Some((id, _)) = ESTANDAR.iter().find(|(_, estandar)| *estandar == nombre) {
        return id.0.into();
    }
    // SAFETY: HSTRING entrega un puntero UTF-16 terminado en nulo que vive durante la llamada.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(nombre)) }
}

fn recortar(nombre: &str, bytes: &[u8]) -> Vec<u8> {
    match nombre {
        FORMATO_TEXTO => {
            let pares = bytes.as_chunks::<2>().0;
            let largo = pares.iter().position(|&par| par == [0, 0]).unwrap_or(pares.len());
            if largo == 0 {
                return Vec::new();
            }
            let mut texto = bytes[..largo * 2].to_vec();
            texto.extend([0, 0]);
            texto
        }
        FORMATO_HTML | FORMATO_RTF => {
            let largo = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
            if largo == 0 {
                return Vec::new();
            }
            let mut texto = bytes[..largo].to_vec();
            texto.push(0);
            texto
        }
        _ => bytes.to_vec(),
    }
}

fn es_dib(nombre: &str) -> bool {
    nombre == FORMATO_DIBV5 || nombre == FORMATO_DIB
}

pub fn es_propio(ventana: HWND) -> bool {
    // SAFETY: GetClipboardOwner no recibe punteros ni tiene precondiciones.
    unsafe { GetClipboardOwner() }.is_ok_and(|duenio| duenio == ventana)
}

struct Excedido;

fn leer_formato(
    abierto: &Abierto,
    formato: u32,
    guardados: &[Formato],
    disponible: usize,
) -> std::result::Result<Option<Formato>, Excedido> {
    let Some(nombre) = nombre_guardable(formato) else {
        return Ok(None);
    };
    if es_dib(nombre) && guardados.iter().any(|guardado| es_dib(&guardado.nombre)) {
        return Ok(None);
    }
    // SAFETY: el portapapeles está abierto por `abierto`.
    let Ok(dato) = (unsafe { GetClipboardData(formato) }) else {
        return Ok(None);
    };
    let leido = con_memoria(abierto, dato, |bytes| {
        (bytes.len() <= disponible).then(|| recortar(nombre, bytes))
    });
    match leido {
        Some(None) => Err(Excedido),
        Some(Some(datos)) if !datos.is_empty() => {
            Ok(Some(Formato { nombre: nombre.to_owned(), datos }))
        }
        _ => Ok(None),
    }
}

pub fn leer(ventana: HWND) -> Result<Lectura> {
    let abierto = Abierto::abrir(ventana)?;
    if excluido_del_historial(&abierto) {
        return Ok(Lectura::Excluido);
    }
    let mut formatos: Vec<Formato> = Vec::new();
    let mut total: usize = 0;
    let mut formato = 0;
    loop {
        // SAFETY: el portapapeles está abierto por `abierto`, que es lo que exige la enumeración.
        formato = unsafe { EnumClipboardFormats(formato) };
        if formato == 0 {
            break;
        }
        let disponible = TOPE_POR_ITEM.saturating_sub(total);
        match leer_formato(&abierto, formato, &formatos, disponible) {
            Ok(Some(leido)) => {
                total += leido.datos.len();
                formatos.push(leido);
            }
            Ok(None) => {}
            Err(Excedido) => return Ok(Lectura::MuyGrande),
        }
    }
    if formatos.is_empty() {
        return Ok(Lectura::SinContenido);
    }
    Ok(Lectura::Contenido(formatos))
}

struct Bloque {
    formato: u32,
    memoria: HGLOBAL,
}

impl Bloque {
    fn reservar(formato: &Formato) -> Result<Self> {
        let datos = &formato.datos;
        // SAFETY: el bloque se reserva con el largo exacto de `datos` y la copia queda dentro de ese largo; `Bloque` lo libera si nadie lo entrega.
        unsafe {
            let memoria = GlobalAlloc(GMEM_MOVEABLE, datos.len())?;
            let bloque = Self { formato: identificador(&formato.nombre), memoria };
            let puntero = GlobalLock(memoria);
            if puntero.is_null() {
                return Err(Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(datos.as_ptr(), puntero.cast::<u8>(), datos.len());
            let _ = GlobalUnlock(memoria);
            Ok(bloque)
        }
    }

    fn entregar(self, _abierto: &Abierto) -> Result<()> {
        // SAFETY: el portapapeles está abierto y vaciado por este hilo; si SetClipboardData acepta el bloque, pasa a ser del sistema y no se libera acá.
        unsafe { SetClipboardData(self.formato, Some(HANDLE(self.memoria.0))) }?;
        std::mem::forget(self);
        Ok(())
    }
}

impl Drop for Bloque {
    fn drop(&mut self) {
        // SAFETY: el bloque sigue siendo nuestro porque `entregar` no llegó a cederlo.
        let _ = unsafe { GlobalFree(Some(self.memoria)) };
    }
}

fn intentar_escribir(ventana: HWND, formatos: &[Formato]) -> Result<()> {
    let bloques = formatos.iter().map(Bloque::reservar).collect::<Result<Vec<_>>>()?;
    let abierto = Abierto::intentar(ventana)?;
    // SAFETY: el portapapeles está abierto por `abierto`.
    unsafe { EmptyClipboard() }?;
    bloques.into_iter().try_for_each(|bloque| bloque.entregar(&abierto))
}

pub fn escribir(ventana: HWND, formatos: &[Formato]) -> Result<()> {
    let limite = Instant::now() + PLAZO_DE_ESCRITURA;
    loop {
        match intentar_escribir(ventana, formatos) {
            Err(_) if Instant::now() < limite => sleep(ESPERA_ENTRE_INTENTOS),
            resultado => return resultado,
        }
    }
}
