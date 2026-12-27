use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use windows::Win32::Foundation::{E_FAIL, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LWIN, VK_MENU,
    VK_RETURN, VK_RWIN, VK_SHIFT, VK_UP, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    SetWindowsHookExW, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};
use windows::core::{Error, Result};

use crate::eventos::{Evento, emitir};
use crate::ventana;

const MARCA_PROPIA: usize = 0x4243_4C50;
const TECLA_SIN_USO: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const VENCIMIENTO_DE_REPETICION_MS: u32 = 1500;

static V_TRAGADA: AtomicBool = AtomicBool::new(false);
static ULTIMA_BAJADA: AtomicU32 = AtomicU32::new(0);

fn instalar() -> Result<()> {
    // SAFETY: los ganchos son funciones estáticas con la firma de HOOKPROC y el módulo es el del propio proceso.
    unsafe {
        let modulo = HINSTANCE(GetModuleHandleW(None)?.0);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho_de_teclado), Some(modulo), 0)?;
        SetWindowsHookExW(WH_MOUSE_LL, Some(gancho_de_mouse), Some(modulo), 0)?;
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

fn apretada(tecla: VIRTUAL_KEY) -> bool {
    // SAFETY: GetAsyncKeyState no recibe punteros ni tiene precondiciones.
    unsafe { GetAsyncKeyState(tecla.0.into()) < 0 }
}

pub fn win_apretada() -> bool {
    apretada(VK_LWIN) || apretada(VK_RWIN)
}

fn solo_win_apretada() -> bool {
    win_apretada() && !apretada(VK_CONTROL) && !apretada(VK_SHIFT) && !apretada(VK_MENU)
}

fn evento(tecla: VIRTUAL_KEY, banderas: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: tecla,
                dwFlags: banderas,
                dwExtraInfo: MARCA_PROPIA,
                ..Default::default()
            },
        },
    }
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

fn navegacion(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if !ventana::visible() {
        return false;
    }
    let pedido = match VIRTUAL_KEY(tecla.vkCode as u16) {
        VK_UP => Evento::Arriba,
        VK_DOWN => Evento::Abajo,
        VK_RETURN => Evento::Confirmar,
        VK_ESCAPE => Evento::Cerrar,
        _ => return false,
    };
    if baja {
        emitir(pedido);
    }
    true
}

fn hay_que_tragar(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if tecla.dwExtraInfo == MARCA_PROPIA {
        return false;
    }
    if tecla.vkCode == u32::from(VK_V.0) {
        return atajo(tecla, baja);
    }
    navegacion(tecla, baja)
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
