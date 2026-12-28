use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    HWND_MESSAGE, KillTimer, MSG, PostMessageW, RegisterClassW, SetTimer, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_TIMER, WNDCLASSW,
};
use windows::core::w;

use crate::constantes::{FORMATO_TEXTO, PEGAR_ITEM};
use crate::eventos::{Evento, MotivoSinGuardar, emitir};
use crate::historial::{Historial, Tipo};
use crate::portapapeles::{self, Formato, Lectura};
use crate::{miniaturas, origen, registro, resumen, teclado, ventana};

const REINTENTAR_HISTORIAL: u32 = WM_APP + 2;
const RELOJ_DE_SOLTADO: usize = 1;
const PASO_DEL_RELOJ_MS: u32 = 10;
const TOPE_DE_SOLTADO: Duration = Duration::from_secs(2);
const RELOJ_DE_LECTURA: usize = 2;
const ESPERA_DE_LECTURA_MS: u32 = 50;

static VENTANA: AtomicIsize = AtomicIsize::new(0);
static DESTINO_DE_PEGADO: AtomicIsize = AtomicIsize::new(0);

struct Arranque {
    ruta: PathBuf,
    miniaturas: Sender<i64>,
}

thread_local! {
    static ARRANQUE: OnceCell<Arranque> = const { OnceCell::new() };
    static HISTORIAL: RefCell<Option<Historial>> = const { RefCell::new(None) };
    static APP_DE_ORIGEN: RefCell<Option<String>> = const { RefCell::new(None) };
    static LIMITE_DE_SOLTADO: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn con_historial<T>(usar: impl FnOnce(&mut Historial) -> rusqlite::Result<T>) -> Option<T> {
    HISTORIAL.with_borrow_mut(|historial| {
        usar(historial.as_mut()?)
            .inspect_err(|error| registro::anotar(format!("falló el historial: {error}")))
            .ok()
    })
}

fn pedir_miniatura(id: i64) {
    ARRANQUE.with(|arranque| {
        if let Some(arranque) = arranque.get() {
            let _ = arranque.miniaturas.send(id);
        }
    });
}

fn abrir_historial() -> bool {
    let abierto = ARRANQUE
        .with(|arranque| arranque.get().map(|arranque| Historial::abrir(&arranque.ruta)));
    let historial = match abierto {
        Some(Ok(historial)) => historial,
        Some(Err(error)) => {
            registro::anotar(format!("no se pudo abrir el historial: {error}"));
            return false;
        }
        None => return false,
    };
    if let Err(error) = historial.purgar_borrados() {
        registro::anotar(format!("no se pudieron purgar los borrados: {error}"));
    }
    match historial.imagenes_sin_miniatura() {
        Ok(pendientes) => pendientes.into_iter().for_each(pedir_miniatura),
        Err(error) => {
            registro::anotar(format!("no se pudieron listar las miniaturas pendientes: {error}"));
        }
    }
    HISTORIAL.set(Some(historial));
    true
}

fn asegurar_historial() -> bool {
    HISTORIAL.with_borrow(Option::is_some) || abrir_historial()
}

fn leer_al_arrancar(ventana: HWND) {
    if portapapeles::es_propio(ventana) {
        return;
    }
    if let Ok(Lectura::Contenido(formatos)) = portapapeles::leer(ventana)
        && con_historial(|historial| historial.tocar_si_existe(&formatos)) == Some(true)
    {
        emitir(Evento::HistorialCambio);
    }
}

fn arrancar_historial(ventana: HWND) {
    if HISTORIAL.with_borrow(Option::is_some) || !abrir_historial() {
        return;
    }
    APP_DE_ORIGEN.set(None);
    leer_al_arrancar(ventana);
}

fn guardar_copia(formatos: &[Formato]) {
    let resumen = resumen::resumir(formatos);
    let app = APP_DE_ORIGEN.take();
    if !asegurar_historial() {
        emitir(Evento::CopiaSinGuardar(MotivoSinGuardar::Ilegible));
        return;
    }
    let guardado =
        con_historial(|historial| historial.guardar(formatos, &resumen, app.as_deref()));
    let Some(guardado) = guardado else {
        emitir(Evento::CopiaSinGuardar(MotivoSinGuardar::Ilegible));
        return;
    };
    if guardado.nuevo && resumen::clasificar(formatos) == Tipo::Imagen {
        pedir_miniatura(guardado.id);
    }
    emitir(Evento::HistorialCambio);
}

fn al_copiar(ventana: HWND) {
    if portapapeles::es_propio(ventana) {
        return;
    }
    match portapapeles::leer(ventana) {
        Ok(Lectura::Contenido(formatos)) => guardar_copia(&formatos),
        Ok(Lectura::SinContenido) => {}
        Ok(Lectura::Excluido) => emitir(Evento::CopiaSinGuardar(MotivoSinGuardar::Excluida)),
        Ok(Lectura::MuyGrande) => emitir(Evento::CopiaSinGuardar(MotivoSinGuardar::MuyGrande)),
        Err(error) => {
            registro::anotar(format!("no se pudo leer el portapapeles: {error}"));
            emitir(Evento::CopiaSinGuardar(MotivoSinGuardar::Ilegible));
        }
    }
}

fn al_cambiar_el_portapapeles(ventana: HWND) {
    if !portapapeles::es_propio(ventana) {
        APP_DE_ORIGEN.set(origen::app_de_origen());
    }
    // SAFETY: `ventana` es la ventana viva de este hilo y el reloj se identifica por una constante propia.
    unsafe { SetTimer(Some(ventana), RELOJ_DE_LECTURA, ESPERA_DE_LECTURA_MS, None) };
}

fn solo_texto(formatos: &[Formato]) -> &[Formato] {
    formatos
        .iter()
        .position(|formato| formato.nombre == FORMATO_TEXTO)
        .map_or(formatos, |puesto| &formatos[puesto..=puesto])
}

fn ventana_activa() -> isize {
    // SAFETY: GetForegroundWindow no recibe punteros ni tiene precondiciones.
    unsafe { GetForegroundWindow().0 as isize }
}

fn detener_pegado(ventana: HWND) {
    // SAFETY: `ventana` es la ventana viva de este hilo y el reloj se identifica por una constante propia.
    let _ = unsafe { KillTimer(Some(ventana), RELOJ_DE_SOLTADO) };
    LIMITE_DE_SOLTADO.set(None);
}

fn pegar_item(ventana: HWND, id: i64, sin_formato: bool) {
    // SAFETY: `ventana` es la ventana viva de este hilo; KillTimer solo devuelve Ok si el reloj estaba armado.
    if unsafe { KillTimer(Some(ventana), RELOJ_DE_LECTURA) }.is_ok() {
        al_copiar(ventana);
    }
    asegurar_historial();
    let Some(Some(item)) = con_historial(|historial| historial.item(id)) else {
        emitir(Evento::FalloAlPegar);
        return;
    };
    let formatos = if sin_formato { solo_texto(&item.formatos) } else { &item.formatos };
    if let Err(error) = portapapeles::escribir(ventana, formatos) {
        registro::anotar(format!("no se pudo escribir el portapapeles: {error}"));
        emitir(Evento::FalloAlPegar);
        return;
    }
    con_historial(|historial| historial.tocar(id));
    emitir(Evento::Pegado);
    LIMITE_DE_SOLTADO.set(Some(Instant::now() + TOPE_DE_SOLTADO));
    // SAFETY: `ventana` es la ventana viva de este hilo y el reloj se identifica por una constante propia.
    unsafe { SetTimer(Some(ventana), RELOJ_DE_SOLTADO, PASO_DEL_RELOJ_MS, None) };
}

fn mandar_la_tecla(ventana: HWND) {
    let destino = DESTINO_DE_PEGADO.load(Ordering::Relaxed);
    if destino == 0 || ventana_activa() != destino {
        detener_pegado(ventana);
        emitir(Evento::FalloAlPegar);
        return;
    }
    let listo = !ventana::visible() && teclado::modificadores_sueltos();
    let a_tiempo = LIMITE_DE_SOLTADO.get().is_some_and(|limite| Instant::now() < limite);
    if !listo && a_tiempo {
        return;
    }
    detener_pegado(ventana);
    if listo {
        teclado::pegar();
    } else {
        emitir(Evento::FalloAlPegar);
    }
}

unsafe extern "system" fn procesar(
    ventana: HWND,
    mensaje: u32,
    parametro: WPARAM,
    datos: LPARAM,
) -> LRESULT {
    match mensaje {
        WM_CLIPBOARDUPDATE => al_cambiar_el_portapapeles(ventana),
        WM_TIMER if parametro.0 == RELOJ_DE_LECTURA => {
            // SAFETY: `ventana` es la ventana viva que recibe el mensaje y el reloj se identifica por una constante propia.
            let _ = unsafe { KillTimer(Some(ventana), RELOJ_DE_LECTURA) };
            al_copiar(ventana);
        }
        WM_TIMER if parametro.0 == RELOJ_DE_SOLTADO => mandar_la_tecla(ventana),
        PEGAR_ITEM => pegar_item(ventana, datos.0 as i64, parametro.0 != 0),
        REINTENTAR_HISTORIAL => arrancar_historial(ventana),
        // SAFETY: se reenvían sin tocar los mismos argumentos que entregó el sistema.
        _ => return unsafe { DefWindowProcW(ventana, mensaje, parametro, datos) },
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

fn correr(ruta: PathBuf) {
    let ventana = match crear_ventana() {
        Ok(ventana) => ventana,
        Err(error) => {
            registro::anotar(format!("no se pudo crear la ventana del núcleo: {error}"));
            return;
        }
    };
    let miniaturas = miniaturas::lanzar(ruta.clone());
    ARRANQUE.with(|arranque| {
        let _ = arranque.set(Arranque { ruta, miniaturas });
    });
    VENTANA.store(ventana.0 as isize, Ordering::Relaxed);
    arrancar_historial(ventana);
    let mut mensaje = MSG::default();
    // SAFETY: `mensaje` es una variable local que vive durante todo el bucle.
    unsafe {
        while GetMessageW(&mut mensaje, None, 0, 0).0 > 0 {
            DispatchMessageW(&mensaje);
        }
    }
}

fn avisar(mensaje: u32, parametro: WPARAM, datos: LPARAM) -> bool {
    let ventana = VENTANA.load(Ordering::Relaxed);
    if ventana == 0 {
        return false;
    }
    // SAFETY: PostMessageW valida el identificador de ventana y falla con error si ya no existe.
    unsafe { PostMessageW(Some(HWND(ventana as *mut _)), mensaje, parametro, datos) }.is_ok()
}

pub fn lanzar(ruta: PathBuf) {
    thread::spawn(move || correr(ruta));
}

pub fn pedir_pegado(id: i64, sin_formato: bool) {
    DESTINO_DE_PEGADO.store(ventana_activa(), Ordering::Relaxed);
    if !avisar(PEGAR_ITEM, WPARAM(usize::from(sin_formato)), LPARAM(id as isize)) {
        emitir(Evento::FalloAlPegar);
    }
}

pub fn reintentar_historial() {
    avisar(REINTENTAR_HISTORIAL, WPARAM(0), LPARAM(0));
}
