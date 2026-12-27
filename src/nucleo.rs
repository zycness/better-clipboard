use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    PostMessageW, RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE,
    WM_TIMER, WNDCLASSW,
};
use windows::core::w;

use crate::constantes::PEGAR_ITEM;
use crate::eventos::{Evento, emitir};
use crate::historial::Historial;
use crate::portapapeles::{self, Formato, Lectura};
use crate::{resumen, teclado};

const RELOJ_DE_SOLTADO: usize = 1;
const PASO_DEL_RELOJ_MS: u32 = 10;
const RELOJ_DE_LECTURA: usize = 2;
const ESPERA_DE_LECTURA_MS: u32 = 50;

static VENTANA: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static HISTORIAL: RefCell<Option<Historial>> = const { RefCell::new(None) };
    static ITEM_PEDIDO: Cell<i64> = const { Cell::new(0) };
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
    match con_historial(|historial| historial.guardar(formatos, &resumen)) {
        Some(true) => println!("copiado: {resumen}"),
        Some(false) => println!("repetido: {resumen}"),
        None => return,
    }
    emitir(Evento::HistorialCambio);
}

fn al_copiar(ventana: HWND) {
    if portapapeles::es_propio(ventana) {
        return;
    }
    match portapapeles::leer(ventana) {
        Ok(Lectura::Contenido(formatos)) => guardar_copia(&formatos),
        Ok(Lectura::SinContenido) => println!("copia sin formatos guardables"),
        Ok(Lectura::Excluido) => println!("copia excluida del historial"),
        Ok(Lectura::MuyGrande) => println!("copia demasiado grande para el historial"),
        Err(error) => println!("no se pudo leer el portapapeles: {error}"),
    }
}

fn pegar_item(ventana: HWND, id: i64) {
    // SAFETY: `ventana` es la ventana viva de este hilo; KillTimer solo devuelve Ok si el reloj estaba armado.
    if unsafe { KillTimer(Some(ventana), RELOJ_DE_LECTURA) }.is_ok() {
        al_copiar(ventana);
    }
    let Some(Some(item)) = con_historial(|historial| historial.item(id)) else {
        emitir(Evento::FalloAlPegar("Ese ítem ya no está en el historial".into()));
        return;
    };
    match portapapeles::escribir(ventana, &item.formatos) {
        Ok(()) => {
            teclado::pegar();
            con_historial(|historial| historial.tocar(id));
            println!("pegado: {}", item.resumen);
            emitir(Evento::Pegado);
        }
        Err(error) => emitir(Evento::FalloAlPegar(format!("No se pudo pegar: {error}"))),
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
            PEGAR_ITEM => {
                ITEM_PEDIDO.set(datos.0 as i64);
                SetTimer(Some(ventana), RELOJ_DE_SOLTADO, PASO_DEL_RELOJ_MS, None);
            }
            WM_TIMER if parametro.0 == RELOJ_DE_SOLTADO && !teclado::win_apretada() => {
                let _ = KillTimer(Some(ventana), RELOJ_DE_SOLTADO);
                pegar_item(ventana, ITEM_PEDIDO.get());
            }
            WM_TIMER if parametro.0 == RELOJ_DE_SOLTADO => {}
            _ => return DefWindowProcW(ventana, mensaje, parametro, datos),
        }
    }
    LRESULT(0)
}

fn crear_ventana() -> windows::core::Result<HWND> {
    // SAFETY: la clase y la ventana se crean en el hilo que después corre su bucle de mensajes.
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
        Ok(ventana)
    }
}

fn preparar(ruta: &PathBuf) -> Result<HWND, String> {
    let historial = Historial::abrir(ruta).map_err(|error| error.to_string())?;
    HISTORIAL.set(Some(historial));
    crear_ventana().map_err(|error| error.to_string())
}

fn correr(ruta: PathBuf, aviso: mpsc::Sender<Result<(), String>>) {
    let preparado = preparar(&ruta);
    let _ = aviso.send(preparado.as_ref().map(|_| ()).map_err(Clone::clone));
    let Ok(ventana) = preparado else {
        return;
    };
    VENTANA.store(ventana.0 as isize, Ordering::Relaxed);
    al_copiar(ventana);
    let mut mensaje = MSG::default();
    // SAFETY: `mensaje` es una variable local que vive durante todo el bucle.
    unsafe {
        while GetMessageW(&mut mensaje, None, 0, 0).0 > 0 {
            DispatchMessageW(&mensaje);
        }
    }
}

pub fn lanzar(ruta: PathBuf) -> Result<(), String> {
    let (aviso, espera) = mpsc::channel();
    thread::spawn(move || correr(ruta, aviso));
    espera.recv().map_err(|error| error.to_string())?
}

pub fn pedir_pegado(id: i64) {
    let ventana = HWND(VENTANA.load(Ordering::Relaxed) as *mut _);
    // SAFETY: PostMessageW valida el identificador de ventana y falla con error si ya no existe.
    let _ = unsafe { PostMessageW(Some(ventana), PEGAR_ITEM, WPARAM(0), LPARAM(id as isize)) };
}
