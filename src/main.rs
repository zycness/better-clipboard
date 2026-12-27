mod constantes;
mod historial;
mod portapapeles;
mod resumen;
mod teclado;

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_TIMER,
    WNDCLASSW,
};
use windows::core::w;

use constantes::ATAJO_PEDIDO;
use historial::Historial;
use portapapeles::{Formato, Lectura};

const RELOJ_DE_SOLTADO: usize = 1;
const PASO_DEL_RELOJ_MS: u32 = 10;
const RELOJ_DE_LECTURA: usize = 2;
const ESPERA_DE_LECTURA_MS: u32 = 50;
const CARPETA: &str = "better-clipboard";
const ARCHIVO: &str = "historial.db";

thread_local! {
    static HISTORIAL: RefCell<Option<Historial>> = const { RefCell::new(None) };
    static ACTUAL_EN_HISTORIAL: Cell<bool> = const { Cell::new(false) };
}

fn con_historial<T>(usar: impl FnOnce(&mut Historial) -> rusqlite::Result<T>) -> Option<T> {
    HISTORIAL.with_borrow_mut(|historial| {
        usar(historial.as_mut()?)
            .inspect_err(|error| println!("falló el historial: {error}"))
            .ok()
    })
}

fn guardar_copia(formatos: &[Formato]) {
    let resumen = resumen::resumir(formatos);
    let guardado = con_historial(|historial| historial.guardar(formatos, &resumen));
    ACTUAL_EN_HISTORIAL.set(guardado.is_some());
    match guardado {
        Some(true) => println!("copiado: {resumen}"),
        Some(false) => println!("repetido: {resumen}"),
        None => {}
    }
}

fn al_copiar(ventana: HWND) {
    if portapapeles::es_propio(ventana) {
        return;
    }
    ACTUAL_EN_HISTORIAL.set(false);
    match portapapeles::leer(ventana) {
        Ok(Lectura::Contenido(formatos)) => guardar_copia(&formatos),
        Ok(Lectura::SinContenido) => println!("copia sin formatos guardables"),
        Ok(Lectura::Excluido) => println!("copia excluida del historial"),
        Ok(Lectura::MuyGrande) => println!("copia demasiado grande para el historial"),
        Err(error) => println!("no se pudo leer el portapapeles: {error}"),
    }
}

fn pegar_anterior(ventana: HWND) {
    // SAFETY: `ventana` es la ventana viva de este hilo; KillTimer solo devuelve Ok si el reloj estaba armado.
    if unsafe { KillTimer(Some(ventana), RELOJ_DE_LECTURA) }.is_ok() {
        al_copiar(ventana);
    }
    let salteados = i64::from(ACTUAL_EN_HISTORIAL.get());
    let Some(Some(item)) = con_historial(|historial| historial.reciente(salteados)) else {
        println!("Win+V: todavía no hay un ítem anterior");
        return;
    };
    match portapapeles::escribir(ventana, &item.formatos) {
        Ok(()) => {
            teclado::pegar();
            con_historial(|historial| historial.tocar(item.id));
            ACTUAL_EN_HISTORIAL.set(true);
            println!("pegado: {}", item.resumen);
        }
        Err(error) => println!("no se pudo escribir el portapapeles: {error}"),
    }
}

unsafe extern "system" fn procesar(
    ventana: HWND,
    mensaje: u32,
    parametro: WPARAM,
    datos: LPARAM,
) -> LRESULT {
    // SAFETY: `ventana` es la ventana viva que recibe el mensaje y los relojes se identifican por constantes propias.
    unsafe {
        match mensaje {
            WM_CLIPBOARDUPDATE => {
                SetTimer(Some(ventana), RELOJ_DE_LECTURA, ESPERA_DE_LECTURA_MS, None);
            }
            WM_TIMER if parametro.0 == RELOJ_DE_LECTURA => {
                let _ = KillTimer(Some(ventana), RELOJ_DE_LECTURA);
                al_copiar(ventana);
            }
            ATAJO_PEDIDO => {
                SetTimer(Some(ventana), RELOJ_DE_SOLTADO, PASO_DEL_RELOJ_MS, None);
            }
            WM_TIMER if parametro.0 == RELOJ_DE_SOLTADO && !teclado::win_apretada() => {
                let _ = KillTimer(Some(ventana), RELOJ_DE_SOLTADO);
                pegar_anterior(ventana);
            }
            WM_TIMER if parametro.0 == RELOJ_DE_SOLTADO => {}
            _ => return DefWindowProcW(ventana, mensaje, parametro, datos),
        }
    }
    LRESULT(0)
}

fn abrir_historial() -> Result<Historial, Box<dyn Error>> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("falta la variable LOCALAPPDATA")?;
    let carpeta = PathBuf::from(base).join(CARPETA);
    std::fs::create_dir_all(&carpeta)?;
    Ok(Historial::abrir(&carpeta.join(ARCHIVO))?)
}

fn main() -> Result<(), Box<dyn Error>> {
    HISTORIAL.set(Some(abrir_historial()?));
    // SAFETY: la clase y la ventana se crean y se usan en este mismo hilo, que corre el bucle de mensajes hasta que el proceso termina.
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = w!("BetterClipboard");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procesar),
            hInstance: modulo.into(),
            lpszClassName: clase,
            ..Default::default()
        });
        let ventana = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            clase,
            clase,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(modulo.into()),
            None,
        )?;
        AddClipboardFormatListener(ventana)?;
        teclado::instalar_gancho(ventana)?;
        println!("escuchando el portapapeles; Win+V pega el ítem anterior; Ctrl+C cierra");
        al_copiar(ventana);

        let mut mensaje = MSG::default();
        while GetMessageW(&mut mensaje, None, 0, 0).0 > 0 {
            DispatchMessageW(&mensaje);
        }
    }
    Ok(())
}
