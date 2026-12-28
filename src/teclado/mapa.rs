use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, ToUnicodeEx, VIRTUAL_KEY, VK_1, VK_9, VK_APPS, VK_BACK, VK_CAPITAL,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_HOME, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_P, VK_PACKET, VK_PRIOR,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, KBDLLHOOKSTRUCT,
};

use super::estado::{aplicar_tecla_muerta, ensamblar_utf16, recibir_tecla_muerta};
use super::{apretada, ctrl_real, encendida, win_apretada};
use crate::eventos::Tecla;

static TECLA_MUERTA: AtomicU32 = AtomicU32::new(0);
static SUSTITUTO_ALTO: AtomicU16 = AtomicU16::new(0);

pub(super) fn limpiar_composicion() {
    TECLA_MUERTA.store(0, Ordering::Relaxed);
    SUSTITUTO_ALTO.store(0, Ordering::Relaxed);
}

fn cargar_muerta() -> Option<char> {
    let codigo = TECLA_MUERTA.load(Ordering::Relaxed);
    (codigo != 0).then(|| char::from_u32(codigo)).flatten()
}

fn guardar_muerta(muerta: Option<char>) {
    TECLA_MUERTA.store(muerta.map_or(0, u32::from), Ordering::Relaxed);
}

fn con_tecla_muerta(texto: String) -> Destino {
    let (siguiente, compuesto) = aplicar_tecla_muerta(cargar_muerta(), texto);
    guardar_muerta(siguiente);
    Destino::Emite(Tecla::Texto(compuesto))
}

fn paquete_unicode(unidad: u16) -> Destino {
    let previa = match SUSTITUTO_ALTO.load(Ordering::Relaxed) {
        0 => None,
        alta => Some(alta),
    };
    let (siguiente, letra) = ensamblar_utf16(previa, unidad);
    SUSTITUTO_ALTO.store(siguiente.unwrap_or(0), Ordering::Relaxed);
    match letra {
        Some(letra) => con_tecla_muerta(letra.to_string()),
        None => Destino::Traga,
    }
}

const SIN_ALTERAR_EL_TECLADO: u32 = 1 << 2;
const APRETADA: u8 = 0x80;
const ENCENDIDA: u8 = 1;
const TECLAS: usize = 256;
const MODIFICADORES: [VIRTUAL_KEY; 11] = [
    VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU,
    VK_RMENU, VK_LWIN, VK_RWIN,
];

const FLECHAS: [(VIRTUAL_KEY, fn() -> Tecla); 8] = [
    (VK_UP, || Tecla::Arriba),
    (VK_DOWN, || Tecla::Abajo),
    (VK_PRIOR, || Tecla::RePag),
    (VK_NEXT, || Tecla::AvPag),
    (VK_HOME, || Tecla::Inicio),
    (VK_END, || Tecla::Fin),
    (VK_RIGHT, || Tecla::Derecha),
    (VK_LEFT, || Tecla::Izquierda),
];

pub(super) enum Destino {
    Pasa,
    Traga,
    Emite(Tecla),
}

struct Modificadores {
    shift: bool,
    control: bool,
}

fn numero(codigo: VIRTUAL_KEY) -> Option<u8> {
    (VK_1.0..=VK_9.0).contains(&codigo.0).then(|| (codigo.0 - VK_1.0 + 1) as u8)
}

fn escrito(tecla: &KBDLLHOOKSTRUCT) -> Destino {
    let mut estado = [0u8; TECLAS];
    for modificador in MODIFICADORES {
        if apretada(modificador) {
            estado[usize::from(modificador.0)] = APRETADA;
        }
    }
    for traba in [VK_CAPITAL, VK_NUMLOCK] {
        if encendida(traba) {
            estado[usize::from(traba.0)] = ENCENDIDA;
        }
    }
    if let Some(propia) = estado.get_mut(tecla.vkCode as usize) {
        *propia |= APRETADA;
    }
    let mut letras = [0u16; 8];
    // SAFETY: el estado y el búfer son arreglos locales vivos con su largo, y la bandera pide no alterar el estado del teclado.
    let cantidad = unsafe {
        let hilo = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let distribucion = GetKeyboardLayout(hilo);
        ToUnicodeEx(
            tecla.vkCode,
            tecla.scanCode,
            &estado,
            &mut letras,
            SIN_ALTERAR_EL_TECLADO,
            Some(distribucion),
        )
    };
    if cantidad < 0 {
        let Some(muerta) = char::from_u32(u32::from(letras[0])).filter(|letra| !letra.is_control())
        else {
            return Destino::Traga;
        };
        let (siguiente, emitida) = recibir_tecla_muerta(cargar_muerta(), muerta);
        guardar_muerta(siguiente);
        return emitida.map_or(Destino::Traga, |texto| Destino::Emite(Tecla::Texto(texto)));
    }
    let traducidas = &letras[..(cantidad as usize).min(letras.len())];
    let texto: String =
        String::from_utf16_lossy(traducidas).chars().filter(|letra| !letra.is_control()).collect();
    if texto.is_empty() { Destino::Pasa } else { con_tecla_muerta(texto) }
}

fn tecla_especial(codigo: VIRTUAL_KEY, shift: bool) -> Option<Tecla> {
    match codigo {
        VK_TAB => Some(Tecla::Tab { atras: shift }),
        VK_ESCAPE => Some(Tecla::Escape),
        VK_RETURN => Some(Tecla::Enter { sin_formato: shift }),
        VK_BACK => Some(Tecla::Retroceso),
        VK_DELETE => Some(Tecla::Suprimir),
        VK_APPS => Some(Tecla::Menu),
        VK_F10 if shift => Some(Tecla::Menu),
        _ => None,
    }
}

fn destino_sin_ctrl(tecla: &KBDLLHOOKSTRUCT, codigo: VIRTUAL_KEY, mods: Modificadores) -> Destino {
    if let Some((_, crear)) = FLECHAS.iter().find(|(clave, _)| *clave == codigo) {
        limpiar_composicion();
        return Destino::Emite(crear());
    }
    if let Some(especial) = tecla_especial(codigo, mods.shift) {
        limpiar_composicion();
        return Destino::Emite(especial);
    }
    if mods.control { Destino::Pasa } else { escrito(tecla) }
}

fn destino_con_ctrl(codigo: VIRTUAL_KEY, shift: bool) -> Destino {
    limpiar_composicion();
    match codigo {
        VK_RETURN => Destino::Traga,
        VK_BACK => Destino::Emite(Tecla::VaciarBusqueda),
        VK_DELETE if shift => Destino::Emite(Tecla::BorrarHistorial),
        VK_DELETE => Destino::Traga,
        VK_Z if !shift => Destino::Emite(Tecla::Deshacer),
        VK_P if !shift => Destino::Emite(Tecla::Fijar),
        _ if !shift => numero(codigo).map_or(Destino::Pasa, |fila| Destino::Emite(Tecla::Numero(fila))),
        _ => Destino::Pasa,
    }
}

pub(super) fn destino(tecla: &KBDLLHOOKSTRUCT) -> Destino {
    let codigo = VIRTUAL_KEY(tecla.vkCode as u16);
    if MODIFICADORES.contains(&codigo) || win_apretada() {
        return Destino::Pasa;
    }
    if codigo == VK_PACKET {
        return paquete_unicode(tecla.scanCode as u16);
    }
    SUSTITUTO_ALTO.store(0, Ordering::Relaxed);
    let mods = Modificadores { shift: apretada(VK_SHIFT), control: apretada(VK_CONTROL) };
    if apretada(VK_MENU) {
        return if mods.control { escrito(tecla) } else { Destino::Pasa };
    }
    if ctrl_real() {
        return destino_con_ctrl(codigo, mods.shift);
    }
    destino_sin_ctrl(tecla, codigo, mods)
}

pub(super) fn repite(tecla: &Tecla) -> bool {
    matches!(
        tecla,
        Tecla::Arriba
            | Tecla::Abajo
            | Tecla::RePag
            | Tecla::AvPag
            | Tecla::Retroceso
            | Tecla::Texto(_)
    )
}
