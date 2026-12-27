use crate::constantes::{
    FORMATO_ARCHIVOS, FORMATO_DIB, FORMATO_DIBV5, FORMATO_HTML, FORMATO_PNG, FORMATO_RTF,
    FORMATO_TEXTO,
};
use crate::historial::Tipo;
use crate::portapapeles::Formato;

const LARGO_DEL_RESUMEN: usize = 200;
const UNIDADES_A_MIRAR: usize = 1000;
const INICIO_DE_RUTAS: usize = 0;
const RUTAS_ANCHAS: usize = 16;
const ANCHO_DIB: usize = 4;
const ALTO_DIB: usize = 8;
const ANCHO_PNG: usize = 16;
const ALTO_PNG: usize = 20;

pub fn datos_de<'a>(formatos: &'a [Formato], nombre: &str) -> Option<&'a [u8]> {
    formatos
        .iter()
        .find(|formato| formato.nombre == nombre)
        .map(|formato| formato.datos.as_slice())
}

fn cuatro_bytes(bytes: &[u8], posicion: usize) -> Option<[u8; 4]> {
    bytes.get(posicion..posicion + 4)?.try_into().ok()
}

fn unidades(bytes: &[u8]) -> impl Iterator<Item = u16> + '_ {
    bytes.chunks_exact(2).map(|par| u16::from_le_bytes([par[0], par[1]]))
}

pub fn caracteres(bytes: &[u8]) -> impl Iterator<Item = char> + '_ {
    char::decode_utf16(unidades(bytes).take_while(|&unidad| unidad != 0))
        .map(|letra| letra.unwrap_or(char::REPLACEMENT_CHARACTER))
}

fn texto(bytes: &[u8]) -> String {
    let principio: Vec<u16> = unidades(bytes)
        .take_while(|&unidad| unidad != 0)
        .take(UNIDADES_A_MIRAR)
        .collect();
    let decodificado = String::from_utf16_lossy(&principio);
    let junto = decodificado.split_whitespace().collect::<Vec<_>>().join(" ");
    junto.chars().take(LARGO_DEL_RESUMEN).collect()
}

pub fn rutas(bytes: &[u8]) -> Option<Vec<String>> {
    let inicio = u32::from_le_bytes(cuatro_bytes(bytes, INICIO_DE_RUTAS)?) as usize;
    if u32::from_le_bytes(cuatro_bytes(bytes, RUTAS_ANCHAS)?) == 0 {
        return None;
    }
    let todas: Vec<u16> = unidades(bytes.get(inicio..)?).collect();
    let rutas: Vec<String> = todas
        .split(|&unidad| unidad == 0)
        .take_while(|ruta| !ruta.is_empty())
        .map(String::from_utf16_lossy)
        .collect();
    (!rutas.is_empty()).then_some(rutas)
}

pub fn nombre_de_archivo(ruta: &str) -> &str {
    ruta.rsplit('\\').next().unwrap_or(ruta)
}

fn archivos(bytes: &[u8]) -> Option<String> {
    let rutas = rutas(bytes)?;
    let nombre = nombre_de_archivo(rutas.first()?);
    Some(match rutas.len() {
        1 => nombre.to_owned(),
        cantidad => format!("{cantidad} archivos: {nombre}"),
    })
}

pub fn medida_dib(bytes: &[u8]) -> Option<(u32, u32)> {
    let ancho = i32::from_le_bytes(cuatro_bytes(bytes, ANCHO_DIB)?);
    let alto = i32::from_le_bytes(cuatro_bytes(bytes, ALTO_DIB)?);
    Some((ancho.unsigned_abs(), alto.unsigned_abs()))
}

pub fn medida_png(bytes: &[u8]) -> Option<(u32, u32)> {
    let ancho = u32::from_be_bytes(cuatro_bytes(bytes, ANCHO_PNG)?);
    let alto = u32::from_be_bytes(cuatro_bytes(bytes, ALTO_PNG)?);
    Some((ancho, alto))
}

pub fn resumir(formatos: &[Formato]) -> String {
    if let Some(bytes) = datos_de(formatos, FORMATO_TEXTO) {
        return texto(bytes);
    }
    if let Some(nombres) = datos_de(formatos, FORMATO_ARCHIVOS).and_then(archivos) {
        return nombres;
    }
    let medida = datos_de(formatos, FORMATO_DIBV5)
        .or_else(|| datos_de(formatos, FORMATO_DIB))
        .and_then(medida_dib)
        .or_else(|| datos_de(formatos, FORMATO_PNG).and_then(medida_png));
    if let Some((ancho, alto)) = medida {
        return format!("Imagen {ancho}×{alto}");
    }
    formatos.first().map(|formato| formato.nombre.clone()).unwrap_or_default()
}

pub fn clasificar(formatos: &[Formato]) -> Tipo {
    let hay = |nombre: &str| formatos.iter().any(|formato| formato.nombre == nombre);
    let con_formato = hay(FORMATO_HTML) || hay(FORMATO_RTF);
    if hay(FORMATO_TEXTO) {
        return if con_formato { Tipo::TextoConFormato } else { Tipo::Texto };
    }
    if let Some(rutas) = datos_de(formatos, FORMATO_ARCHIVOS).and_then(rutas) {
        return if rutas.len() == 1 { Tipo::Archivo } else { Tipo::Archivos };
    }
    if hay(FORMATO_DIBV5) || hay(FORMATO_DIB) || hay(FORMATO_PNG) {
        return Tipo::Imagen;
    }
    if con_formato { Tipo::TextoConFormato } else { Tipo::Texto }
}
