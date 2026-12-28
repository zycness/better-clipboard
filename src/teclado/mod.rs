mod constantes;
mod estado;
mod mapa;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU8, Ordering};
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

use crate::eventos::{Evento, Tecla, emitir};
use crate::ventana;

use constantes::VENCIMIENTO_DE_REPETICION_MS;
use estado::{
    AccionDeBajada, EstadoDeTecla, FaseDelPanel, clasificar_bajada, panel_efectivo,
    resolver_subida,
};
use mapa::{Destino, destino, limpiar_composicion, repite};

const MARCA_PROPIA: usize = 0x4243_4C50;
const TECLA_SIN_USO: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const CTRL_FALSA_DE_ALTGR: u32 = 0x21D;
const TECLAS: usize = 256;
const FASE_ESTABLE: u8 = 0;
const FASE_ABRIENDO: u8 = 1;
const FASE_CERRANDO: u8 = 2;

static V_TRAGADA: AtomicBool = AtomicBool::new(false);
static ULTIMA_BAJADA: AtomicU32 = AtomicU32::new(0);
static ESTADOS: [AtomicU8; TECLAS] = [const { AtomicU8::new(0) }; TECLAS];
static BAJADAS: [AtomicU32; TECLAS] = [const { AtomicU32::new(0) }; TECLAS];
static FASE_DEL_PANEL: AtomicU8 = AtomicU8::new(FASE_ESTABLE);
static HORA_DE_FASE: AtomicU32 = AtomicU32::new(0);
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

fn cargar_fase() -> FaseDelPanel {
    let hora = HORA_DE_FASE.load(Ordering::Relaxed);
    match FASE_DEL_PANEL.load(Ordering::Relaxed) {
        FASE_ABRIENDO => FaseDelPanel::Abriendo(hora),
        FASE_CERRANDO => FaseDelPanel::Cerrando(hora),
        _ => FaseDelPanel::Estable,
    }
}

fn guardar_fase(fase: FaseDelPanel) {
    match fase {
        FaseDelPanel::Estable => FASE_DEL_PANEL.store(FASE_ESTABLE, Ordering::Relaxed),
        FaseDelPanel::Abriendo(hora) => {
            HORA_DE_FASE.store(hora, Ordering::Relaxed);
            FASE_DEL_PANEL.store(FASE_ABRIENDO, Ordering::Relaxed);
        }
        FaseDelPanel::Cerrando(hora) => {
            HORA_DE_FASE.store(hora, Ordering::Relaxed);
            FASE_DEL_PANEL.store(FASE_CERRANDO, Ordering::Relaxed);
        }
    }
}

fn panel_activo(ahora: u32) -> bool {
    let (siguiente, activo) = panel_efectivo(cargar_fase(), ventana::visible(), ahora);
    guardar_fase(siguiente);
    if !activo {
        limpiar_composicion();
    }
    activo
}

pub fn seguir_abierto() {
    if FASE_DEL_PANEL.load(Ordering::Relaxed) == FASE_CERRANDO {
        FASE_DEL_PANEL.store(FASE_ESTABLE, Ordering::Relaxed);
    }
}

fn pedir_panel(ahora: u32) {
    let nueva = if panel_activo(ahora) {
        limpiar_composicion();
        FaseDelPanel::Cerrando(ahora)
    } else {
        FaseDelPanel::Abriendo(ahora)
    };
    guardar_fase(nueva);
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
        pedir_panel(tecla.time);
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

fn avisar_ctrl(ahora: u32) {
    let a_la_vista = panel_activo(ahora);
    let con_ctrl = a_la_vista && ctrl_seguido();
    if CTRL_AVISADA.swap(con_ctrl, Ordering::Relaxed) != con_ctrl && a_la_vista {
        emitir(Evento::Ctrl(con_ctrl));
    }
}

fn cierra_el_panel(tecla: &Tecla) -> bool {
    let cierre = ventana::cierre_por_tecla();
    match tecla {
        Tecla::Escape => cierre.escape,
        Tecla::Enter { .. } | Tecla::Numero(_) => cierre.enter,
        _ => false,
    }
}

fn emitir_bajada(pedida: Tecla, hora: u32) {
    if cierra_el_panel(&pedida) {
        limpiar_composicion();
        guardar_fase(FaseDelPanel::Cerrando(hora));
    }
    emitir(Evento::Tecla(pedida));
}

fn resolver_bajada(tecla: &KBDLLHOOKSTRUCT, repeticion: bool) -> Option<Option<Tecla>> {
    let pedido = if panel_activo(tecla.time) { destino(tecla) } else { Destino::Pasa };
    match pedido {
        Destino::Pasa if !repeticion => None,
        Destino::Pasa | Destino::Traga => Some(None),
        Destino::Emite(pedida) => Some(Some(pedida).filter(|pedida| !repeticion || repite(pedida))),
    }
}

fn bajada(tecla: &KBDLLHOOKSTRUCT) -> bool {
    let indice = tecla.vkCode as usize;
    let (Some(guardado), Some(hora)) = (ESTADOS.get(indice), BAJADAS.get(indice)) else {
        return false;
    };
    let estado = EstadoDeTecla::de_codigo(guardado.load(Ordering::Relaxed));
    let AccionDeBajada::Evaluar { repeticion } =
        clasificar_bajada(estado, hora.load(Ordering::Relaxed), tecla.time)
    else {
        hora.store(tecla.time, Ordering::Relaxed);
        return false;
    };
    let Some(pedida) = resolver_bajada(tecla, repeticion) else {
        guardado.store(EstadoDeTecla::Pasada.codigo(), Ordering::Relaxed);
        hora.store(tecla.time, Ordering::Relaxed);
        return false;
    };
    guardado.store(EstadoDeTecla::Tragada.codigo(), Ordering::Relaxed);
    hora.store(tecla.time, Ordering::Relaxed);
    if let Some(pedida) = pedida {
        emitir_bajada(pedida, tecla.time);
    }
    true
}

fn subida(tecla: &KBDLLHOOKSTRUCT) -> bool {
    let Some(guardado) = ESTADOS.get(tecla.vkCode as usize) else {
        return false;
    };
    let anterior = EstadoDeTecla::de_codigo(
        guardado.swap(EstadoDeTecla::Libre.codigo(), Ordering::Relaxed),
    );
    resolver_subida(anterior)
}

fn hay_que_tragar(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if tecla.dwExtraInfo == MARCA_PROPIA {
        return false;
    }
    limpiar_modificadores_sueltos(Some(VIRTUAL_KEY(tecla.vkCode as u16)));
    seguir_ctrl(tecla, baja);
    avisar_ctrl(tecla.time);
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
    if codigo == HC_ACTION as i32 && boton {
        // SAFETY: con HC_ACTION, Windows garantiza que `datos` apunta a un MSLLHOOKSTRUCT válido durante la llamada.
        let mouse = unsafe { &*(datos.0 as *const MSLLHOOKSTRUCT) };
        if panel_activo(mouse.time) && !ventana::contiene(mouse.pt) {
            limpiar_composicion();
            guardar_fase(FaseDelPanel::Cerrando(mouse.time));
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
    hora: u32,
) {
    let nueva = activa.0 as isize;
    let anterior = APP_ACTIVA.swap(nueva, Ordering::Relaxed);
    if nueva != 0 && nueva != anterior && panel_activo(hora) && !ventana::es_el_panel(activa) {
        limpiar_composicion();
        guardar_fase(FaseDelPanel::Cerrando(hora));
        emitir(Evento::Cerrar);
    }
}
