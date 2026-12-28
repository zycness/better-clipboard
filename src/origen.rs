use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, PWSTR};

const LARGO_DE_RUTA: usize = 1024;
const UNIDADES_DE_TRADUCCION: usize = 2;
const CLAVE_DE_TRADUCCION: &str = "\\VarFileInfo\\Translation";

thread_local! {
    static CONOCIDAS: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

fn ejecutable(ventana: HWND) -> Option<String> {
    let mut proceso = 0u32;
    // SAFETY: `proceso` es una variable local que vive durante la llamada; la API valida la ventana.
    unsafe { GetWindowThreadProcessId(ventana, Some(&mut proceso)) };
    if proceso == 0 {
        return None;
    }
    // SAFETY: OpenProcess no recibe punteros; la manija se cierra más abajo en esta función.
    let manija = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, proceso) }.ok()?;
    let mut ruta = [0u16; LARGO_DE_RUTA];
    let mut largo = ruta.len() as u32;
    // SAFETY: `manija` está abierta, el búfer es local y `largo` trae su capacidad; la manija se cierra una sola vez.
    let leida = unsafe {
        let leida = QueryFullProcessImageNameW(
            manija,
            PROCESS_NAME_WIN32,
            PWSTR(ruta.as_mut_ptr()),
            &mut largo,
        );
        let _ = CloseHandle(manija);
        leida
    };
    leida.ok()?;
    Some(String::from_utf16_lossy(ruta.get(..largo as usize)?))
}

fn valor<'a>(
    bloque: &'a [u16],
    clave: &HSTRING,
    unidades: impl Fn(u32) -> usize,
) -> Option<&'a [u16]> {
    let mut puntero: *mut c_void = std::ptr::null_mut();
    let mut largo = 0u32;
    // SAFETY: `bloque` es un bloque de versión completo que llenó GetFileVersionInfoW y los dos destinos son locales.
    let encontrado =
        unsafe { VerQueryValueW(bloque.as_ptr().cast(), clave, &mut puntero, &mut largo) };
    if !encontrado.as_bool() || puntero.is_null() {
        return None;
    }
    let inicio = (puntero as usize).checked_sub(bloque.as_ptr() as usize)?;
    if inicio % size_of::<u16>() != 0 {
        return None;
    }
    let inicio = inicio / size_of::<u16>();
    bloque.get(inicio..inicio.checked_add(unidades(largo))?)
}

fn descripcion(ruta: &str) -> Option<String> {
    let archivo = HSTRING::from(ruta);
    // SAFETY: HSTRING entrega un puntero UTF-16 terminado en nulo que vive durante la llamada.
    let bytes = unsafe { GetFileVersionInfoSizeW(&archivo, None) };
    if bytes == 0 {
        return None;
    }
    let mut bloque = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
    // SAFETY: `bloque` reserva al menos `bytes` bytes, que es el largo que se le informa a la API.
    unsafe { GetFileVersionInfoW(&archivo, None, bytes, bloque.as_mut_ptr().cast()) }.ok()?;
    let traduccion = valor(&bloque, &HSTRING::from(CLAVE_DE_TRADUCCION), |largo| {
        largo as usize / size_of::<u16>()
    })?;
    let [idioma, pagina] = *traduccion.get(..UNIDADES_DE_TRADUCCION)? else {
        return None;
    };
    let clave =
        HSTRING::from(format!("\\StringFileInfo\\{idioma:04x}{pagina:04x}\\FileDescription"));
    let unidades = valor(&bloque, &clave, |largo| largo as usize)?;
    let texto = String::from_utf16_lossy(unidades);
    let limpio = texto.trim_matches(|letra: char| letra == '\0' || letra.is_whitespace());
    (!limpio.is_empty()).then(|| limpio.to_owned())
}

fn sin_extension(ruta: &str) -> Option<String> {
    Some(Path::new(ruta).file_stem()?.to_str()?.to_owned())
}

fn nombre_de(ventana: HWND) -> Option<String> {
    let ruta = ejecutable(ventana)?;
    CONOCIDAS.with_borrow_mut(|conocidas| {
        conocidas
            .entry(ruta)
            .or_insert_with_key(|ruta| descripcion(ruta).or_else(|| sin_extension(ruta)))
            .clone()
    })
}

fn ventana_activa() -> Option<HWND> {
    // SAFETY: GetForegroundWindow no recibe punteros ni tiene precondiciones.
    let activa = unsafe { GetForegroundWindow() };
    (!activa.is_invalid()).then_some(activa)
}

pub fn app_de_origen() -> Option<String> {
    // SAFETY: GetClipboardOwner no recibe punteros ni tiene precondiciones.
    let duenio = unsafe { GetClipboardOwner() }.ok();
    duenio.and_then(nombre_de).or_else(|| ventana_activa().and_then(nombre_de))
}
