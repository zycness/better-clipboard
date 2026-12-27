mod constantes;
mod portapapeles;
mod teclado;

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_TIMER,
    WNDCLASSW,
};
use windows::core::{Result, w};

use constantes::ATAJO_PEDIDO;

const TOPE_DEL_HISTORIAL: usize = 200;
const RELOJ_DE_SOLTADO: usize = 1;
const PASO_DEL_RELOJ_MS: u32 = 10;
const RELOJ_DE_LECTURA: usize = 2;
const ESPERA_DE_LECTURA_MS: u32 = 50;
const LARGO_DEL_RESUMEN: usize = 60;

thread_local! {
    static HISTORIAL: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn resumen(texto: &str) -> String {
    let mut corto: String = texto
        .chars()
        .take(LARGO_DEL_RESUMEN)
        .map(|letra| if letra.is_control() { ' ' } else { letra })
        .collect();
    if texto.chars().nth(LARGO_DEL_RESUMEN).is_some() {
        corto.push('…');
    }
    corto
}

fn al_copiar(ventana: HWND) {
    match portapapeles::leer_texto(ventana) {
        Ok(Some(texto)) if !texto.is_empty() => HISTORIAL.with_borrow_mut(|historial| {
            historial.retain(|guardado| *guardado != texto);
            println!("copiado: {}", resumen(&texto));
            historial.insert(0, texto);
            historial.truncate(TOPE_DEL_HISTORIAL);
        }),
        Ok(_) => println!("copia sin texto o excluida del historial"),
        Err(error) => println!("no se pudo leer el portapapeles: {error}"),
    }
}

fn pegar_anterior(ventana: HWND) {
    let Some(anterior) = HISTORIAL.with_borrow(|historial| historial.get(1).cloned()) else {
        println!("Win+V: todavía no hay un ítem anterior");
        return;
    };
    match portapapeles::escribir_texto(ventana, &anterior) {
        Ok(()) => {
            teclado::pegar();
            println!("pegado: {}", resumen(&anterior));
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

fn main() -> Result<()> {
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

        let mut mensaje = MSG::default();
        while GetMessageW(&mut mensaje, None, 0, 0).0 > 0 {
            DispatchMessageW(&mensaje);
        }
    }
    Ok(())
}
