mod constantes;

use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;

pub use constantes::*;

use crate::eventos::MotivoSinGuardar;
use crate::historial::{Filtro, Tipo};

const MINUTO_MS: i64 = 60_000;
const HORA_MS: i64 = 60 * MINUTO_MS;
const DIA_MS: i64 = 24 * HORA_MS;
const MINUTOS_POR_HORA: i64 = 60;
const DIAS_CON_NOMBRE: i64 = 6;
const EPOCA_DE_WINDOWS_MS: i64 = 11_644_473_600_000;
const TICS_POR_MS: i64 = 10_000;
const MESES: [&str; 12] =
    ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
const KILO: usize = 1024;
const MEGA: usize = KILO * KILO;

fn tics(ms: i64) -> FILETIME {
    let tics = ((ms + EPOCA_DE_WINDOWS_MS) * TICS_POR_MS) as u64;
    FILETIME { dwLowDateTime: tics as u32, dwHighDateTime: (tics >> 32) as u32 }
}

fn desfase_local_ms(ahora_ms: i64) -> i64 {
    let universal = tics(ahora_ms);
    let mut local = FILETIME::default();
    // SAFETY: los dos punteros son a variables locales vivas del tamaño que espera la API.
    if unsafe { FileTimeToLocalFileTime(&universal, &mut local) }.is_err() {
        return 0;
    }
    let en_tics = |hora: FILETIME| ((hora.dwHighDateTime as i64) << 32) | hora.dwLowDateTime as i64;
    (en_tics(local) - en_tics(universal)) / TICS_POR_MS
}

fn fecha(dia: i64) -> (i64, usize, i64) {
    let corrido = dia + 719_468;
    let era = corrido.div_euclid(146_097);
    let dia_de_era = corrido.rem_euclid(146_097);
    let anio_de_era =
        (dia_de_era - dia_de_era / 1_460 + dia_de_era / 36_524 - dia_de_era / 146_096) / 365;
    let dia_del_anio = dia_de_era - (365 * anio_de_era + anio_de_era / 4 - anio_de_era / 100);
    let mes_desde_marzo = (5 * dia_del_anio + 2) / 153;
    let dia_del_mes = dia_del_anio - (153 * mes_desde_marzo + 2) / 5 + 1;
    let mes = if mes_desde_marzo < 10 { mes_desde_marzo + 3 } else { mes_desde_marzo - 9 };
    let anio = anio_de_era + era * 400 + i64::from(mes <= 2);
    (anio, (mes - 1) as usize, dia_del_mes)
}

pub fn marca_de_hora() -> String {
    let ahora_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |pasado| pasado.as_millis() as i64);
    let local_ms = ahora_ms + desfase_local_ms(ahora_ms);
    let segundos = local_ms.div_euclid(1000);
    let (anio, mes, dia) = fecha(segundos.div_euclid(86_400));
    let en_dia = segundos.rem_euclid(86_400);
    let hora = en_dia / 3600;
    let minuto = (en_dia % 3600) / 60;
    let segundo = en_dia % 60;
    format!("{anio:04}-{:02}-{dia:02} {hora:02}:{minuto:02}:{segundo:02}", mes + 1)
}

#[derive(Clone, Copy)]
pub struct Reloj {
    ahora_ms: i64,
    desfase_ms: i64,
}

impl Reloj {
    pub fn ahora() -> Self {
        let ahora_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |pasado| pasado.as_millis() as i64);
        Self { ahora_ms, desfase_ms: desfase_local_ms(ahora_ms) }
    }

    fn dia(&self, ms: i64) -> i64 {
        (ms + self.desfase_ms).div_euclid(DIA_MS)
    }

    pub fn hora_relativa(&self, usado_ms: i64) -> String {
        let pasado = self.ahora_ms - usado_ms;
        if pasado < MINUTO_MS {
            return "recién".into();
        }
        let minutos = pasado / MINUTO_MS;
        if minutos < MINUTOS_POR_HORA {
            return format!("hace {minutos} min");
        }
        let dia_de_uso = self.dia(usado_ms);
        match self.dia(self.ahora_ms) - dia_de_uso {
            0 => format!("hace {} h", pasado / HORA_MS),
            1 => "ayer".into(),
            dias if dias <= DIAS_CON_NOMBRE => format!("hace {dias} días"),
            _ => {
                let (anio, mes, dia) = fecha(dia_de_uso);
                let (anio_actual, _, _) = fecha(self.dia(self.ahora_ms));
                if anio == anio_actual {
                    format!("{dia} {}", MESES[mes])
                } else {
                    format!("{dia} {} {anio}", MESES[mes])
                }
            }
        }
    }
}

pub fn con_miles(cantidad: usize) -> String {
    let digitos = cantidad.to_string();
    let mut texto = String::with_capacity(digitos.len() + digitos.len() / 3);
    for (posicion, digito) in digitos.chars().enumerate() {
        if posicion > 0 && (digitos.len() - posicion) % 3 == 0 {
            texto.push('.');
        }
        texto.push(digito);
    }
    texto
}

pub fn nombre_del_tipo(tipo: Tipo) -> &'static str {
    match tipo {
        Tipo::Texto => "Texto",
        Tipo::TextoConFormato => "Texto con formato",
        Tipo::Imagen => "Imagen",
        Tipo::Archivo => "Archivo",
        Tipo::Archivos => "Archivos",
    }
}

pub fn nombre_del_filtro(filtro: Filtro) -> &'static str {
    match filtro {
        Filtro::Todo => "Todo",
        Filtro::Fijados => "Fijados",
        Filtro::Texto => "Texto",
        Filtro::Imagenes => "Imágenes",
        Filtro::Archivos => "Archivos",
    }
}

pub fn filtro_vacio(filtro: Filtro) -> &'static str {
    match filtro {
        Filtro::Imagenes => "No hay imágenes en el historial",
        Filtro::Archivos => "No hay archivos en el historial",
        _ => "No hay textos en el historial",
    }
}

pub fn aviso_de_copia(motivo: &MotivoSinGuardar) -> &'static str {
    match motivo {
        MotivoSinGuardar::MuyGrande => "La última copia no se guardó: pesa más de 64 MB.",
        MotivoSinGuardar::Excluida => "La última copia no se guardó: la app pidió no guardarla.",
        MotivoSinGuardar::Ilegible => "La última copia no se guardó: no se pudo leer.",
    }
}

pub fn sin_resultados(busqueda: &str, filtro: Filtro) -> String {
    match filtro {
        Filtro::Todo => format!("Nada con «{busqueda}»"),
        _ => format!("Nada con «{busqueda}» en {}", nombre_del_filtro(filtro)),
    }
}

pub fn resultados_afuera(cantidad: usize) -> String {
    match cantidad {
        1 => "Hay 1 resultado en el resto del historial.".into(),
        _ => format!("Hay {} resultados en el resto del historial.", con_miles(cantidad)),
    }
}

fn items(cantidad: usize) -> String {
    match cantidad {
        1 => "1 ítem".into(),
        _ => format!("{} ítems", con_miles(cantidad)),
    }
}

pub fn pregunta_de_borrado(cantidad: usize) -> String {
    format!("¿Borrar {} del historial?", items(cantidad))
}

pub fn consecuencia_del_borrado(fijados: usize) -> String {
    match fijados {
        0 => "No se puede deshacer.".into(),
        1 => "El fijado se queda. No se puede deshacer.".into(),
        _ => format!("Los {} fijados se quedan. No se puede deshacer.", con_miles(fijados)),
    }
}

pub fn boton_de_borrado(cantidad: usize) -> String {
    format!("Borrar {}", items(cantidad))
}

pub fn caracteres(cantidad: usize) -> String {
    match cantidad {
        1 => "1 carácter".into(),
        _ => format!("{} caracteres", con_miles(cantidad)),
    }
}

pub fn truncado(mostrados: usize, total: usize) -> String {
    format!(
        "Se muestran los primeros {} de {} caracteres.",
        con_miles(mostrados),
        con_miles(total)
    )
}

pub fn archivos(cantidad: usize) -> String {
    match cantidad {
        1 => "1 archivo".into(),
        _ => format!("{} archivos", con_miles(cantidad)),
    }
}

pub fn medida_de_imagen(ancho: u32, alto: u32, bytes: usize) -> String {
    let peso = if bytes < KILO {
        format!("{bytes} B")
    } else if bytes < MEGA {
        format!("{} KB", bytes / KILO)
    } else {
        let decimas = bytes * 10 / MEGA;
        format!("{},{} MB", con_miles(decimas / 10), decimas % 10)
    };
    format!("{ancho}×{alto}{SEPARADOR}{peso}")
}
