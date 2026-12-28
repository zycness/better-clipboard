use super::constantes::{TOPE_DE_TRANSICION_MS, VENCIMIENTO_DE_REPETICION_MS};
use crate::eventos::Tecla;
use crate::ventana::CierrePorTecla;

const ACENTO_AGUDO: [(char, char); 12] = [
    ('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú'), ('y', 'ý'),
    ('A', 'Á'), ('E', 'É'), ('I', 'Í'), ('O', 'Ó'), ('U', 'Ú'), ('Y', 'Ý'),
];
const APOSTROFE: [(char, char); 14] = [
    ('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú'), ('y', 'ý'), ('c', 'ç'),
    ('A', 'Á'), ('E', 'É'), ('I', 'Í'), ('O', 'Ó'), ('U', 'Ú'), ('Y', 'Ý'), ('C', 'Ç'),
];
const ACENTO_GRAVE: [(char, char); 10] = [
    ('a', 'à'), ('e', 'è'), ('i', 'ì'), ('o', 'ò'), ('u', 'ù'),
    ('A', 'À'), ('E', 'È'), ('I', 'Ì'), ('O', 'Ò'), ('U', 'Ù'),
];
const CIRCUNFLEJO: [(char, char); 10] = [
    ('a', 'â'), ('e', 'ê'), ('i', 'î'), ('o', 'ô'), ('u', 'û'),
    ('A', 'Â'), ('E', 'Ê'), ('I', 'Î'), ('O', 'Ô'), ('U', 'Û'),
];
const DIERESIS: [(char, char); 12] = [
    ('a', 'ä'), ('e', 'ë'), ('i', 'ï'), ('o', 'ö'), ('u', 'ü'), ('y', 'ÿ'),
    ('A', 'Ä'), ('E', 'Ë'), ('I', 'Ï'), ('O', 'Ö'), ('U', 'Ü'), ('Y', 'Ÿ'),
];
const VIRGULILLA: [(char, char); 6] = [
    ('a', 'ã'), ('n', 'ñ'), ('o', 'õ'), ('A', 'Ã'), ('N', 'Ñ'), ('O', 'Õ'),
];
const CEDILLA: [(char, char); 2] = [('c', 'ç'), ('C', 'Ç')];

fn normalizar_muerta(muerta: char) -> char {
    match muerta {
        '\u{0301}' => '´',
        '\u{0300}' => '`',
        '\u{0302}' => '^',
        '\u{0308}' => '¨',
        '\u{0303}' => '~',
        '\u{0327}' => '¸',
        otra => otra,
    }
}

fn tabla_de_muerta(muerta: char) -> Option<&'static [(char, char)]> {
    match normalizar_muerta(muerta) {
        '´' => Some(&ACENTO_AGUDO),
        '\'' => Some(&APOSTROFE),
        '`' => Some(&ACENTO_GRAVE),
        '^' => Some(&CIRCUNFLEJO),
        '¨' | '"' => Some(&DIERESIS),
        '~' => Some(&VIRGULILLA),
        '¸' => Some(&CEDILLA),
        _ => None,
    }
}

fn componer_caracter(muerta: char, base: char) -> Option<char> {
    let tabla = tabla_de_muerta(muerta)?;
    tabla.iter().find_map(|&(entrada, salida)| (entrada == base).then_some(salida))
}

pub(super) fn recibir_tecla_muerta(pendiente: Option<char>, nueva: char) -> (Option<char>, Option<String>) {
    let nueva = normalizar_muerta(nueva);
    match pendiente {
        None => (Some(nueva), None),
        Some(previa) if previa == nueva => (None, Some(previa.to_string())),
        Some(previa) => (None, Some(format!("{previa}{nueva}"))),
    }
}

pub(super) fn aplicar_tecla_muerta(pendiente: Option<char>, texto: String) -> (Option<char>, String) {
    let Some(muerta) = pendiente else {
        return (None, texto);
    };
    if texto == " " {
        return (None, muerta.to_string());
    }
    let mut letras = texto.chars();
    let Some(primera) = letras.next() else {
        return (Some(muerta), texto);
    };
    if let Some(compuesta) = componer_caracter(muerta, primera) {
        let mut salida = String::with_capacity(texto.len());
        salida.push(compuesta);
        salida.push_str(letras.as_str());
        (None, salida)
    } else {
        (None, format!("{muerta}{texto}"))
    }
}

pub(super) fn ensamblar_utf16(alta_previa: Option<u16>, unidad: u16) -> (Option<u16>, Option<char>) {
    if (0xD800..=0xDBFF).contains(&unidad) {
        return (Some(unidad), None);
    }
    if (0xDC00..=0xDFFF).contains(&unidad) {
        let compuesta = alta_previa.and_then(|alta| {
            let punto = 0x10000 + ((u32::from(alta) - 0xD800) << 10) + (u32::from(unidad) - 0xDC00);
            char::from_u32(punto)
        });
        return (None, compuesta);
    }
    let letra = char::from_u32(u32::from(unidad)).filter(|letra| !letra.is_control());
    (None, letra)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum EstadoDeTecla {
    Libre,
    Tragada,
    Pasada,
}

impl EstadoDeTecla {
    pub(super) fn codigo(self) -> u8 {
        match self {
            EstadoDeTecla::Libre => 0,
            EstadoDeTecla::Tragada => 1,
            EstadoDeTecla::Pasada => 2,
        }
    }

    pub(super) fn de_codigo(codigo: u8) -> Self {
        match codigo {
            1 => EstadoDeTecla::Tragada,
            2 => EstadoDeTecla::Pasada,
            _ => EstadoDeTecla::Libre,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AccionDeBajada {
    Pasar,
    Evaluar { repeticion: bool },
}

pub(super) fn clasificar_bajada(
    estado: EstadoDeTecla,
    ultima_hora: u32,
    ahora: u32,
) -> AccionDeBajada {
    let vigente = ahora.wrapping_sub(ultima_hora) < VENCIMIENTO_DE_REPETICION_MS;
    match estado {
        EstadoDeTecla::Pasada if vigente => AccionDeBajada::Pasar,
        EstadoDeTecla::Tragada if vigente => AccionDeBajada::Evaluar { repeticion: true },
        _ => AccionDeBajada::Evaluar { repeticion: false },
    }
}

pub(super) fn resolver_subida(estado: EstadoDeTecla) -> bool {
    estado == EstadoDeTecla::Tragada
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FaseDelPanel {
    Estable,
    Abriendo(u32),
    Cerrando(u32),
}

fn transcurrido_ms(ahora: u32, inicio: u32) -> u32 {
    let diferencia = ahora.wrapping_sub(inicio);
    if diferencia > i32::MAX as u32 { 0 } else { diferencia }
}

pub(super) fn panel_efectivo(
    fase: FaseDelPanel,
    visible_real: bool,
    ahora: u32,
) -> (FaseDelPanel, bool) {
    match fase {
        FaseDelPanel::Estable => (FaseDelPanel::Estable, visible_real),
        FaseDelPanel::Abriendo(inicio) => {
            if visible_real || transcurrido_ms(ahora, inicio) >= TOPE_DE_TRANSICION_MS {
                (FaseDelPanel::Estable, visible_real)
            } else {
                (fase, true)
            }
        }
        FaseDelPanel::Cerrando(inicio) => {
            if !visible_real || transcurrido_ms(ahora, inicio) >= TOPE_DE_TRANSICION_MS {
                (FaseDelPanel::Estable, visible_real)
            } else {
                (fase, false)
            }
        }
    }
}

pub(super) fn cierra_con_tecla(tecla: &Tecla, cierre: CierrePorTecla) -> bool {
    match tecla {
        Tecla::Escape => cierre.escape,
        Tecla::Enter { .. } => cierre.enter,
        _ => false,
    }
}

pub(super) struct EstadoDeCtrl {
    pub avisada: bool,
    pub visible_real: bool,
    pub apretada: bool,
}

pub(super) fn actualizar_aviso_ctrl(estado: EstadoDeCtrl) -> (bool, Option<bool>) {
    let con_ctrl = estado.visible_real && estado.apretada;
    let aviso = (con_ctrl != estado.avisada && estado.visible_real).then_some(con_ctrl);
    (con_ctrl, aviso)
}

#[cfg(test)]
mod pruebas {
    use super::super::constantes::{TOPE_DE_TRANSICION_MS, VENCIMIENTO_DE_REPETICION_MS};
    use super::{
        AccionDeBajada, EstadoDeCtrl, EstadoDeTecla, FaseDelPanel, actualizar_aviso_ctrl,
        aplicar_tecla_muerta, cierra_con_tecla, clasificar_bajada, ensamblar_utf16, panel_efectivo,
        recibir_tecla_muerta, resolver_subida,
    };
    use crate::eventos::Tecla;
    use crate::ventana::CierrePorTecla;

    #[test]
    fn tecla_muerta_compone_y_responde_a_espacio_y_repeticion() {
        let (pendiente, salida) = recibir_tecla_muerta(None, '´');
        assert_eq!((pendiente, salida), (Some('´'), None));
        assert_eq!(aplicar_tecla_muerta(pendiente, "a".into()), (None, "á".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '¨');
        assert_eq!(aplicar_tecla_muerta(pendiente, "u".into()), (None, "ü".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '´');
        assert_eq!(aplicar_tecla_muerta(pendiente, " ".into()), (None, "´".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '´');
        assert_eq!(recibir_tecla_muerta(pendiente, '´'), (None, Some("´".into())));

        let (pendiente, _) = recibir_tecla_muerta(None, '´');
        assert_eq!(aplicar_tecla_muerta(pendiente, "n".into()), (None, "´n".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '´');
        assert_eq!(aplicar_tecla_muerta(pendiente, "c".into()), (None, "´c".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '\'');
        assert_eq!(aplicar_tecla_muerta(pendiente, "c".into()), (None, "ç".into()));

        let (pendiente, _) = recibir_tecla_muerta(None, '\'');
        assert_eq!(aplicar_tecla_muerta(pendiente, "n".into()), (None, "'n".into()));
    }

    #[test]
    fn par_sustituto_arma_emoji_y_descarta_baja_suelta() {
        let (alta, primero) = ensamblar_utf16(None, 0xD83D);
        assert_eq!((alta, primero), (Some(0xD83D), None));
        assert_eq!(ensamblar_utf16(alta, 0xDE00), (None, Some('😀')));
        assert_eq!(ensamblar_utf16(None, 0xDE00), (None, None));
        assert_eq!(ensamblar_utf16(Some(0xD83D), 'x' as u16), (None, Some('x')));
    }

    #[test]
    fn tecla_mantenida_al_abrir_pasa_y_vence_si_se_pierde_subida() {
        assert_eq!(clasificar_bajada(EstadoDeTecla::Pasada, 1000, 1200), AccionDeBajada::Pasar);
        assert!(!resolver_subida(EstadoDeTecla::Pasada));
        assert_eq!(
            clasificar_bajada(EstadoDeTecla::Pasada, 1000, 1000 + VENCIMIENTO_DE_REPETICION_MS),
            AccionDeBajada::Evaluar { repeticion: false }
        );
        assert_eq!(
            clasificar_bajada(EstadoDeTecla::Tragada, 1000, 1100),
            AccionDeBajada::Evaluar { repeticion: true }
        );
        assert!(resolver_subida(EstadoDeTecla::Tragada));
    }

    #[test]
    fn estado_abriendo_y_cerrando_se_cura_solo() {
        let (fase, activo) = panel_efectivo(FaseDelPanel::Abriendo(100), false, 200);
        assert_eq!((fase, activo), (FaseDelPanel::Abriendo(100), true));
        assert_eq!(
            panel_efectivo(FaseDelPanel::Abriendo(100), false, 95),
            (FaseDelPanel::Abriendo(100), true)
        );
        assert_eq!(
            panel_efectivo(FaseDelPanel::Abriendo(100), false, 100 + TOPE_DE_TRANSICION_MS),
            (FaseDelPanel::Estable, false)
        );
        assert_eq!(
            panel_efectivo(FaseDelPanel::Abriendo(100), true, 150),
            (FaseDelPanel::Estable, true)
        );

        let (fase, activo) = panel_efectivo(FaseDelPanel::Cerrando(u32::MAX - 10), true, 20);
        assert_eq!((fase, activo), (FaseDelPanel::Cerrando(u32::MAX - 10), false));
        assert_eq!(
            panel_efectivo(FaseDelPanel::Cerrando(100), true, 100 + TOPE_DE_TRANSICION_MS),
            (FaseDelPanel::Estable, true)
        );
        assert_eq!(
            panel_efectivo(FaseDelPanel::Cerrando(100), false, 150),
            (FaseDelPanel::Estable, false)
        );
    }

    #[test]
    fn cierra_con_tecla_ignora_ctrl_numero_y_respeta_estado() {
        let ambos = CierrePorTecla { escape: true, enter: true };
        assert!(cierra_con_tecla(&Tecla::Escape, ambos));
        assert!(cierra_con_tecla(&Tecla::Enter { sin_formato: false }, ambos));
        assert!(cierra_con_tecla(&Tecla::Enter { sin_formato: true }, ambos));
        assert!(!cierra_con_tecla(&Tecla::Numero(1), ambos));
        assert!(!cierra_con_tecla(&Tecla::Numero(9), ambos));

        let en_ver = CierrePorTecla { escape: false, enter: true };
        assert!(!cierra_con_tecla(&Tecla::Escape, en_ver));
        assert!(cierra_con_tecla(&Tecla::Enter { sin_formato: false }, en_ver));

        let en_dialogo = CierrePorTecla { escape: false, enter: false };
        assert!(!cierra_con_tecla(&Tecla::Escape, en_dialogo));
        assert!(!cierra_con_tecla(&Tecla::Enter { sin_formato: false }, en_dialogo));
    }

    #[test]
    fn aviso_de_ctrl_emite_al_soltar_mientras_panel_sigue_visible() {
        assert_eq!(
            actualizar_aviso_ctrl(EstadoDeCtrl { avisada: false, visible_real: true, apretada: true }),
            (true, Some(true))
        );
        assert_eq!(
            actualizar_aviso_ctrl(EstadoDeCtrl { avisada: true, visible_real: true, apretada: false }),
            (false, Some(false))
        );
        assert_eq!(
            actualizar_aviso_ctrl(EstadoDeCtrl { avisada: true, visible_real: false, apretada: false }),
            (false, None)
        );
    }
}
