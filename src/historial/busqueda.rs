use std::ops::Range;

use crate::constantes::{FORMATO_ARCHIVOS, FORMATO_TEXTO};
use crate::portapapeles::Formato;
use crate::resumen::{caracteres, datos_de, nombre_de_archivo, rutas};

const TOPE_DE_CARACTERES: usize = 10_000;
const LARGO_DEL_FRAGMENTO: usize = 60;
const ANTES_DE_LA_COINCIDENCIA: usize = 20;
const SEPARADOR_DE_NOMBRES: &str = ", ";
const CORTE: char = '…';
const VIRGULILLA: char = '\u{303}';

pub(super) struct Plegado {
    letra: char,
    desde: usize,
    hasta: usize,
}

fn es_marca(letra: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&letra)
}

fn sin_tilde(letra: char) -> char {
    match letra {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        otra => otra,
    }
}

fn absorber_marca(plegado: &mut [Plegado], marca: char, hasta: usize) {
    let Some(anterior) = plegado.last_mut() else {
        return;
    };
    if marca == VIRGULILLA && anterior.letra == 'n' {
        anterior.letra = 'ñ';
    }
    anterior.hasta = hasta;
}

pub(super) fn plegar(texto: &str) -> Vec<Plegado> {
    let mut plegado: Vec<Plegado> = Vec::with_capacity(texto.len());
    for (desde, original) in texto.char_indices() {
        let hasta = desde + original.len_utf8();
        if es_marca(original) {
            absorber_marca(&mut plegado, original, hasta);
            continue;
        }
        for minuscula in original.to_lowercase().filter(|&letra| !es_marca(letra)) {
            plegado.push(Plegado { letra: sin_tilde(minuscula), desde, hasta });
        }
    }
    plegado
}

pub(super) fn normalizar(texto: &str) -> String {
    plegar(texto).into_iter().map(|plegado| plegado.letra).collect()
}

pub(super) fn palabras(busqueda: &str) -> Vec<String> {
    busqueda
        .split_whitespace()
        .map(normalizar)
        .filter(|palabra| !palabra.is_empty())
        .collect()
}

fn apariciones<'a>(
    plegado: &'a [Plegado],
    palabra: &'a str,
) -> impl Iterator<Item = &'a [Plegado]> + 'a {
    plegado
        .windows(palabra.chars().count())
        .filter(move |ventana| ventana.iter().map(|letra| letra.letra).eq(palabra.chars()))
}

fn rango(aparicion: &[Plegado]) -> Option<Range<usize>> {
    Some(aparicion.first()?.desde..aparicion.last()?.hasta)
}

pub fn coincidencias(texto: &str, busqueda: &str) -> Vec<Range<usize>> {
    let palabras = palabras(busqueda);
    if palabras.is_empty() {
        return Vec::new();
    }
    let plegado = plegar(texto);
    let mut rangos: Vec<Range<usize>> = palabras
        .iter()
        .flat_map(|palabra| apariciones(&plegado, palabra))
        .filter_map(rango)
        .collect();
    rangos.sort_by_key(|rango| (rango.start, rango.end));
    let mut unidos: Vec<Range<usize>> = Vec::with_capacity(rangos.len());
    for rango in rangos {
        match unidos.last_mut() {
            Some(ultimo) if rango.start <= ultimo.end => ultimo.end = ultimo.end.max(rango.end),
            _ => unidos.push(rango),
        }
    }
    unidos
}

pub(super) fn contenido(formatos: &[Formato]) -> String {
    let mut junto: String = datos_de(formatos, FORMATO_TEXTO)
        .map(|bytes| caracteres(bytes).take(TOPE_DE_CARACTERES).collect())
        .unwrap_or_default();
    for ruta in datos_de(formatos, FORMATO_ARCHIVOS).and_then(rutas).unwrap_or_default() {
        if !junto.is_empty() {
            junto.push_str(SEPARADOR_DE_NOMBRES);
        }
        junto.push_str(nombre_de_archivo(&ruta));
    }
    junto
}

pub(super) fn buscable(formatos: &[Formato], app: Option<&str>) -> String {
    let mut junto = contenido(formatos);
    if let Some(app) = app {
        junto.push('\n');
        junto.push_str(app);
    }
    normalizar(&junto)
}

pub(super) fn recortar_alrededor(
    contenido: &str,
    plegado: &[Plegado],
    palabra: &str,
) -> Option<String> {
    let largo = palabra.chars().count();
    let puesto = plegado
        .windows(largo)
        .position(|ventana| ventana.iter().map(|letra| letra.letra).eq(palabra.chars()))?;
    let desde = puesto.saturating_sub(ANTES_DE_LA_COINCIDENCIA);
    let hasta = (desde + LARGO_DEL_FRAGMENTO).max(puesto + largo).min(plegado.len());
    let trozo = contenido.get(plegado.get(desde)?.desde..plegado.get(hasta - 1)?.hasta)?;
    let mut fragmento = String::with_capacity(trozo.len() + 2 * CORTE.len_utf8());
    if desde > 0 {
        fragmento.push(CORTE);
    }
    for (numero, parte) in trozo.split_whitespace().enumerate() {
        if numero > 0 {
            fragmento.push(' ');
        }
        fragmento.push_str(parte);
    }
    if hasta < plegado.len() {
        fragmento.push(CORTE);
    }
    Some(fragmento)
}
