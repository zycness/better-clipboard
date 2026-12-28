mod mapa;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU,
    VK_RCONTROL, VK_RMENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, HC_ACTION,
    KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN,
};
use windows::core::{Error, Result};

use crate::eventos::{Evento, emitir};
use crate::ventana;

use mapa::{Destino, destino, repite};

const MARCA_PROPIA: usize = 0x4243_4C50;
const TECLA_SIN_USO: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const VENCIMIENTO_DE_REPETICION_MS: u32 = 1500;
const CTRL_FALSA_DE_ALTGR: u32 = 0x21D;
const TECLAS: usize = 256;

static V_TRAGADA: AtomicBool = AtomicBool::new(false);
static ULTIMA_BAJADA: AtomicU32 = AtomicU32::new(0);
static TRAGADAS: [AtomicBool; TECLAS] = [const { AtomicBool::new(false) }; TECLAS];
static BAJADAS: [AtomicU32; TECLAS] = [const { AtomicU32::new(0) }; TECLAS];
static CTRL_IZQUIERDA: AtomicBool = AtomicBool::new(false);
static CTRL_DERECHA: AtomicBool = AtomicBool::new(false);
static ALT_GR: AtomicBool = AtomicBool::new(false);
static BAJADA_DE_CTRL_IZQUIERDA: AtomicU32 = AtomicU32::new(0);
static CTRL_AVISADA: AtomicBool = AtomicBool::new(false);
static APP_ACTIVA: AtomicIsize = AtomicIsize::new(0);

fn instalar() -> Result<()> {
    // SAFETY: los ganchos son funciones estáticas con las firmas de HOOKPROC y WINEVENTPROC, el módulo es el del propio proceso y este hilo atiende mensajes mientras viven.
    unsafe {
        let modulo = HINSTANCE(GetModuleHandleW(None)?.0);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho_de_teclado), Some(modulo), 0)?;
        SetWindowsHookExW(WH_MOUSE_LL, Some(gancho_de_mouse), Some(modulo), 0)?;
        APP_ACTIVA.store(GetForegroundWindow().0 as isize, Ordering::Relaxed);
        let cambio = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(cambio_de_app), 0, 0,
            WINEVENT_OUTOFCONTEXT,
        );
        if cambio.is_invalid() {
            return Err(Error::from(E_FAIL));
        }
    }
    Ok(())
}

fn atender_ganchos(aviso: mpsc::Sender<Result<()>>) {
    let instalado = instalar();
    let fallo = instalado.is_err();
    let _ = aviso.send(instalado);
    if fallo {
        return;
    }
    let mut mensaje = MSG::default();
    // SAFETY: `mensaje` es una variable local que vive durante todo el bucle.
    while unsafe { GetMessageW(&mut mensaje, None, 0, 0) }.0 > 0 {}
}

pub fn instalar_ganchos() -> Result<()> {
    let (aviso, espera) = mpsc::channel();
    thread::spawn(move || atender_ganchos(aviso));
    espera.recv().map_err(|_| Error::from(E_FAIL))?
}

pub(super) fn apretada(tecla: VIRTUAL_KEY) -> bool {
    // SAFETY: GetAsyncKeyState no recibe punteros ni tiene precondiciones.
    unsafe { GetAsyncKeyState(tecla.0.into()) < 0 }
}

pub(super) fn encendida(tecla: VIRTUAL_KEY) -> bool {
    // SAFETY: GetKeyState no recibe punteros ni tiene precondiciones.
    unsafe { GetKeyState(tecla.0.into()) & 1 != 0 }
}

pub(super) fn win_apretada() -> bool {
    apretada(VK_LWIN) || apretada(VK_RWIN)
}

pub fn modificadores_sueltos() -> bool {
    !win_apretada() && !apretada(VK_CONTROL) && !apretada(VK_SHIFT) && !apretada(VK_MENU)
}

fn solo_win_apretada() -> bool {
    win_apretada() && !apretada(VK_CONTROL) && !apretada(VK_SHIFT) && !apretada(VK_MENU)
}

fn evento(tecla: VIRTUAL_KEY, banderas: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT { wVk: tecla, dwFlags: banderas, dwExtraInfo: MARCA_PROPIA, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn enviar(eventos: &[INPUT]) {
    // SAFETY: el slice vive durante la llamada y el tamaño informado es el de INPUT.
    unsafe { SendInput(eventos, size_of::<INPUT>() as i32) };
}

pub fn pegar() {
    enviar(&[
        evento(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        evento(VK_V, KEYBD_EVENT_FLAGS(0)),
        evento(VK_V, KEYEVENTF_KEYUP),
        evento(VK_CONTROL, KEYEVENTF_KEYUP),
    ]);
}

fn pedir_panel() {
    enviar(&[
        evento(TECLA_SIN_USO, KEYBD_EVENT_FLAGS(0)),
        evento(TECLA_SIN_USO, KEYEVENTF_KEYUP),
    ]);
    emitir(Evento::Alternar);
}

fn atajo(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if !baja {
        return V_TRAGADA.swap(false, Ordering::Relaxed);
    }
    let desde_la_ultima = tecla.time.wrapping_sub(ULTIMA_BAJADA.load(Ordering::Relaxed));
    let repeticion =
        V_TRAGADA.load(Ordering::Relaxed) && desde_la_ultima < VENCIMIENTO_DE_REPETICION_MS;
    if !repeticion {
        let pedido = solo_win_apretada();
        V_TRAGADA.store(pedido, Ordering::Relaxed);
        if !pedido {
            return false;
        }
        pedir_panel();
    }
    ULTIMA_BAJADA.store(tecla.time, Ordering::Relaxed);
    true
}

fn seguir_ctrl_izquierda(tecla: &KBDLLHOOKSTRUCT, baja: bool) {
    if tecla.scanCode == CTRL_FALSA_DE_ALTGR || ALT_GR.load(Ordering::Relaxed) {
        return;
    }
    if baja && !CTRL_IZQUIERDA.load(Ordering::Relaxed) {
        BAJADA_DE_CTRL_IZQUIERDA.store(tecla.time, Ordering::Relaxed);
    }
    CTRL_IZQUIERDA.store(baja, Ordering::Relaxed);
}

fn seguir_alt_gr(tecla: &KBDLLHOOKSTRUCT, baja: bool) {
    if !baja {
        ALT_GR.store(false, Ordering::Relaxed);
        return;
    }
    let junto_a_ctrl = CTRL_IZQUIERDA.load(Ordering::Relaxed)
        && tecla.time == BAJADA_DE_CTRL_IZQUIERDA.load(Ordering::Relaxed);
    if !ALT_GR.load(Ordering::Relaxed) && junto_a_ctrl {
        ALT_GR.store(true, Ordering::Relaxed);
        CTRL_IZQUIERDA.store(false, Ordering::Relaxed);
    }
}

fn seguir_ctrl(tecla: &KBDLLHOOKSTRUCT, baja: bool) {
    match VIRTUAL_KEY(tecla.vkCode as u16) {
        VK_LCONTROL => seguir_ctrl_izquierda(tecla, baja),
        VK_RCONTROL => CTRL_DERECHA.store(baja, Ordering::Relaxed),
        VK_RMENU => seguir_alt_gr(tecla, baja),
        _ => {}
    }
}

fn limpiar_modificadores_sueltos(excepto: Option<VIRTUAL_KEY>) {
    if excepto != Some(VK_LCONTROL) && !apretada(VK_LCONTROL) {
        CTRL_IZQUIERDA.store(false, Ordering::Relaxed);
    }
    if excepto != Some(VK_RCONTROL) && !apretada(VK_RCONTROL) {
        CTRL_DERECHA.store(false, Ordering::Relaxed);
    }
    if excepto != Some(VK_RMENU) && !apretada(VK_RMENU) {
        ALT_GR.store(false, Ordering::Relaxed);
    }
}

fn ctrl_seguido() -> bool {
    CTRL_IZQUIERDA.load(Ordering::Relaxed) || CTRL_DERECHA.load(Ordering::Relaxed)
}

pub(super) fn ctrl_real() -> bool {
    limpiar_modificadores_sueltos(None);
    ctrl_seguido()
}

fn avisar_ctrl() {
    let a_la_vista = ventana::visible();
    let con_ctrl = a_la_vista && ctrl_seguido();
    if CTRL_AVISADA.swap(con_ctrl, Ordering::Relaxed) != con_ctrl && a_la_vista {
        emitir(Evento::Ctrl(con_ctrl));
    }
}

fn bajada(tecla: &KBDLLHOOKSTRUCT) -> bool {
    let indice = tecla.vkCode as usize;
    let (Some(tragada), Some(hora)) = (TRAGADAS.get(indice), BAJADAS.get(indice)) else {
        return false;
    };
    let desde_la_ultima = tecla.time.wrapping_sub(hora.load(Ordering::Relaxed));
    let repeticion =
        tragada.load(Ordering::Relaxed) && desde_la_ultima < VENCIMIENTO_DE_REPETICION_MS;
    let pedido = if ventana::visible() { destino(tecla) } else { Destino::Pasa };
    let pedida = match pedido {
        Destino::Pasa if !repeticion => {
            tragada.store(false, Ordering::Relaxed);
            return false;
        }
        Destino::Pasa | Destino::Traga => None,
        Destino::Emite(pedida) => Some(pedida).filter(|pedida| !repeticion || repite(pedida)),
    };
    tragada.store(true, Ordering::Relaxed);
    hora.store(tecla.time, Ordering::Relaxed);
    if let Some(pedida) = pedida {
        emitir(Evento::Tecla(pedida));
    }
    true
}

fn subida(tecla: &KBDLLHOOKSTRUCT) -> bool {
    TRAGADAS
        .get(tecla.vkCode as usize)
        .is_some_and(|tragada| tragada.swap(false, Ordering::Relaxed))
}

fn hay_que_tragar(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if tecla.dwExtraInfo == MARCA_PROPIA {
        return false;
    }
    limpiar_modificadores_sueltos(Some(VIRTUAL_KEY(tecla.vkCode as u16)));
    seguir_ctrl(tecla, baja);
    avisar_ctrl();
    if tecla.vkCode == u32::from(VK_V.0) && atajo(tecla, baja) {
        return true;
    }
    if baja { bajada(tecla) } else { subida(tecla) }
}

unsafe extern "system" fn gancho_de_teclado(
    codigo: i32,
    mensaje: WPARAM,
    datos: LPARAM,
) -> LRESULT {
    if codigo == HC_ACTION as i32 {
        // SAFETY: con HC_ACTION, Windows garantiza que `datos` apunta a un KBDLLHOOKSTRUCT válido durante la llamada.
        let tecla = unsafe { &*(datos.0 as *const KBDLLHOOKSTRUCT) };
        let baja = matches!(mensaje.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if hay_que_tragar(tecla, baja) {
            return LRESULT(1);
        }
    }
    // SAFETY: se reenvían sin tocar los mismos argumentos que entregó Windows.
    unsafe { CallNextHookEx(None, codigo, mensaje, datos) }
}

unsafe extern "system" fn gancho_de_mouse(codigo: i32, mensaje: WPARAM, datos: LPARAM) -> LRESULT {
    let boton = matches!(mensaje.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
    if codigo == HC_ACTION as i32 && boton && ventana::visible() {
        // SAFETY: con HC_ACTION, Windows garantiza que `datos` apunta a un MSLLHOOKSTRUCT válido durante la llamada.
        let mouse = unsafe { &*(datos.0 as *const MSLLHOOKSTRUCT) };
        if !ventana::contiene(mouse.pt) {
            emitir(Evento::Cerrar);
        }
    }
    // SAFETY: se reenvían sin tocar los mismos argumentos que entregó Windows.
    unsafe { CallNextHookEx(None, codigo, mensaje, datos) }
}

unsafe extern "system" fn cambio_de_app(
    _gancho: HWINEVENTHOOK,
    _evento: u32,
    activa: HWND,
    _objeto: i32,
    _hijo: i32,
    _hilo: u32,
    _hora: u32,
) {
    let nueva = activa.0 as isize;
    let anterior = APP_ACTIVA.swap(nueva, Ordering::Relaxed);
    if nueva != 0 && nueva != anterior && ventana::visible() && !ventana::es_el_panel(activa) {
        emitir(Evento::Cerrar);
    }
}
