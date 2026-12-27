use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PostMessageW,
    SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};
use windows::core::{Error, Result};

use crate::constantes::ATAJO_PEDIDO;

const MARCA_PROPIA: usize = 0x4243_4C50;
const TECLA_SIN_USO: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const VENCIMIENTO_DE_REPETICION_MS: u32 = 1500;

static VENTANA: AtomicIsize = AtomicIsize::new(0);
static V_TRAGADA: AtomicBool = AtomicBool::new(false);
static ULTIMA_BAJADA: AtomicU32 = AtomicU32::new(0);

fn atender_gancho(aviso: mpsc::Sender<Result<()>>) {
    // SAFETY: `gancho` es una función estática con la firma de HOOKPROC y el módulo es el del propio proceso.
    let instalado = unsafe {
        GetModuleHandleW(None).and_then(|modulo| {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), Some(HINSTANCE(modulo.0)), 0)
        })
    };
    let fallo = instalado.is_err();
    let _ = aviso.send(instalado.map(|_| ()));
    if fallo {
        return;
    }
    let mut mensaje = MSG::default();
    // SAFETY: `mensaje` es una variable local que vive durante todo el bucle.
    while unsafe { GetMessageW(&mut mensaje, None, 0, 0) }.0 > 0 {}
}

pub fn instalar_gancho(ventana: HWND) -> Result<()> {
    VENTANA.store(ventana.0 as isize, Ordering::Relaxed);
    let (aviso, espera) = mpsc::channel();
    thread::spawn(move || atender_gancho(aviso));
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

fn pedir_atajo() {
    enviar(&[
        evento(TECLA_SIN_USO, KEYBD_EVENT_FLAGS(0)),
        evento(TECLA_SIN_USO, KEYEVENTF_KEYUP),
    ]);
    let ventana = HWND(VENTANA.load(Ordering::Relaxed) as *mut _);
    // SAFETY: PostMessageW valida el identificador de ventana y falla con error si ya no existe.
    let _ = unsafe { PostMessageW(Some(ventana), ATAJO_PEDIDO, WPARAM(0), LPARAM(0)) };
}

fn hay_que_tragar(tecla: &KBDLLHOOKSTRUCT, baja: bool) -> bool {
    if tecla.dwExtraInfo == MARCA_PROPIA || tecla.vkCode != u32::from(VK_V.0) {
        return false;
    }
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
        pedir_atajo();
    }
    ULTIMA_BAJADA.store(tecla.time, Ordering::Relaxed);
    true
}

unsafe extern "system" fn gancho(codigo: i32, mensaje: WPARAM, datos: LPARAM) -> LRESULT {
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
