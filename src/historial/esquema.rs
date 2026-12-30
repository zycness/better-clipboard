use std::borrow::Cow;

use rusqlite::types::Type;
use rusqlite::{Connection, Error, OptionalExtension, Result, Row, TransactionBehavior, params};
use sha2::{Digest, Sha256};

use super::busqueda::buscable;
use super::Filtro;
use crate::constantes::{FORMATO_ARCHIVOS, FORMATO_DIB, FORMATO_DIBV5, FORMATO_TEXTO};
use crate::portapapeles::Formato;
use crate::resumen::clasificar;

const NIVEL_DE_COMPRESION: i32 = 3;
const VERSION_DEL_ESQUEMA: i64 = 3;
const COLUMNA_DE_DATOS: usize = 1;
const CABECERA_DE_ARCHIVO_BMP: usize = 14;
const CABECERA_DIB_MINIMA: u32 = 40;
const CABECERAS_CON_MASCARAS_APARTE: [u32; 3] = [40, 108, 124];
const BITS_DEL_DIB: usize = 14;
const COMPRESION_DEL_DIB: usize = 16;
const COLORES_DEL_DIB: usize = 32;
const COMPRESION_POR_MASCARAS: u32 = 3;
const BYTES_DE_MASCARAS: u32 = 12;
const BYTES_POR_COLOR: u32 = 4;

const LEER_VERSION: &str = "PRAGMA user_version";
const TABLAS_V1: &str = "
    CREATE TABLE IF NOT EXISTS items (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        huella BLOB NOT NULL UNIQUE,
        usado INTEGER NOT NULL,
        bytes INTEGER NOT NULL,
        resumen TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS items_por_uso ON items (usado DESC);
    CREATE TABLE IF NOT EXISTS formatos (
        item INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
        orden INTEGER NOT NULL,
        nombre TEXT NOT NULL,
        datos BLOB NOT NULL,
        PRIMARY KEY (item, orden)
    );
";
const TIENE_COMPRIMIDO: &str =
    "SELECT 1 FROM pragma_table_info('formatos') WHERE name = 'comprimido'";
const AGREGAR_COMPRIMIDO: &str =
    "ALTER TABLE formatos ADD COLUMN comprimido INTEGER NOT NULL DEFAULT 0";
const A_VERSION_2: &str = "
    ALTER TABLE items ADD COLUMN usado_ms INTEGER;
    ALTER TABLE items ADD COLUMN app TEXT;
    ALTER TABLE items ADD COLUMN tipo INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE items ADD COLUMN fijado_ms INTEGER;
    ALTER TABLE items ADD COLUMN borrado_ms INTEGER;
    ALTER TABLE items ADD COLUMN busqueda TEXT NOT NULL DEFAULT '';
    CREATE TABLE miniaturas (
        item INTEGER PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
        ancho INTEGER NOT NULL,
        alto INTEGER NOT NULL,
        png BLOB NOT NULL
    );
";
const A_VERSION_3: &str = "ALTER TABLE items ADD COLUMN soltado_ms INTEGER";
const FIJAR_VERSION: &str = "PRAGMA user_version = 3";
const TODOS_LOS_IDS: &str = "SELECT id FROM items";
const COMPLETAR_ITEM: &str = "UPDATE items SET tipo = ?2, busqueda = ?3 WHERE id = ?1";
const FORMATOS_BUSCABLES: &str = "
    SELECT nombre, CASE WHEN nombre IN (?2, ?3) THEN datos ELSE x'' END, 0
    FROM formatos WHERE item = ?1 ORDER BY orden
";
const A_LA_VISTA: &str = " FROM items WHERE borrado_ms IS NULL";

pub(super) fn huella(formatos: &[Formato]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for formato in formatos {
        hash.update(formato.nombre.as_bytes());
        hash.update([0]);
        hash.update((formato.datos.len() as u64).to_le_bytes());
        hash.update(&formato.datos);
    }
    hash.finalize().to_vec()
}

pub(super) fn empacar(formato: &Formato) -> Result<(Cow<'_, [u8]>, bool)> {
    if formato.nombre != FORMATO_DIB && formato.nombre != FORMATO_DIBV5 {
        return Ok((Cow::Borrowed(&formato.datos), false));
    }
    let comprimido = zstd::bulk::compress(&formato.datos, NIVEL_DE_COMPRESION)
        .map_err(|error| Error::ToSqlConversionFailure(Box::new(error)))?;
    Ok((Cow::Owned(comprimido), true))
}

fn desempacar(datos: Vec<u8>, comprimido: bool) -> Result<Vec<u8>> {
    if !comprimido {
        return Ok(datos);
    }
    zstd::stream::decode_all(datos.as_slice()).map_err(|error| {
        Error::FromSqlConversionFailure(COLUMNA_DE_DATOS, Type::Blob, Box::new(error))
    })
}

pub(super) fn formato_de(fila: &Row<'_>) -> Result<Formato> {
    let datos = desempacar(fila.get(COLUMNA_DE_DATOS)?, fila.get(2)?)?;
    Ok(Formato { nombre: fila.get(0)?, datos })
}

pub(super) fn formatos_buscables(conexion: &Connection, id: i64) -> Result<Vec<Formato>> {
    let mut consulta = conexion.prepare_cached(FORMATOS_BUSCABLES)?;
    consulta
        .query_map(params![id, FORMATO_TEXTO, FORMATO_ARCHIVOS], formato_de)?
        .collect()
}

fn completar_viejos(conexion: &Connection) -> Result<()> {
    let mut todos = conexion.prepare(TODOS_LOS_IDS)?;
    let ids = todos.query_map([], |fila| fila.get(0))?.collect::<Result<Vec<i64>>>()?;
    let mut completar = conexion.prepare(COMPLETAR_ITEM)?;
    for id in ids {
        let formatos = formatos_buscables(conexion, id)?;
        completar.execute(params![id, clasificar(&formatos).codigo(), buscable(&formatos, None)])?;
    }
    Ok(())
}

pub(super) fn migrar(conexion: &mut Connection) -> Result<()> {
    let version: i64 = conexion.query_row(LEER_VERSION, [], |fila| fila.get(0))?;
    if version >= VERSION_DEL_ESQUEMA {
        return Ok(());
    }
    let transaccion = conexion.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = transaccion.query_row(LEER_VERSION, [], |fila| fila.get(0))?;
    if version < 1 {
        transaccion.execute_batch(TABLAS_V1)?;
        let existe: Option<i64> =
            transaccion.query_row(TIENE_COMPRIMIDO, [], |fila| fila.get(0)).optional()?;
        if existe.is_none() {
            transaccion.execute_batch(AGREGAR_COMPRIMIDO)?;
        }
    }
    if version < 2 {
        transaccion.execute_batch(A_VERSION_2)?;
        completar_viejos(&transaccion)?;
    }
    if version < VERSION_DEL_ESQUEMA {
        transaccion.execute_batch(A_VERSION_3)?;
        transaccion.execute_batch(FIJAR_VERSION)?;
    }
    transaccion.commit()
}

pub(super) fn consulta_de_fichas(columnas: &str, filtro: Filtro, palabras: usize) -> String {
    let mut consulta = format!("{columnas}{A_LA_VISTA}{}", filtro.condicion());
    for numero in 1..=palabras {
        consulta.push_str(&format!(" AND instr(busqueda, ?{numero}) > 0"));
    }
    consulta
}

pub(super) fn bmp_desde_dib(dib: &[u8]) -> Option<Vec<u8>> {
    let numero = |posicion: usize| -> Option<u32> {
        Some(u32::from_le_bytes(dib.get(posicion..posicion + 4)?.try_into().ok()?))
    };
    let cabecera = numero(0)?;
    if cabecera < CABECERA_DIB_MINIMA {
        return None;
    }
    let bits = u16::from_le_bytes(dib.get(BITS_DEL_DIB..BITS_DEL_DIB + 2)?.try_into().ok()?);
    let colores = match numero(COLORES_DEL_DIB)? {
        0 if bits <= 8 => 1u32 << bits,
        usados => usados,
    };
    let con_mascaras = numero(COMPRESION_DEL_DIB)? == COMPRESION_POR_MASCARAS
        && CABECERAS_CON_MASCARAS_APARTE.contains(&cabecera);
    let mascaras = if con_mascaras { BYTES_DE_MASCARAS } else { 0 };
    let total = u32::try_from(CABECERA_DE_ARCHIVO_BMP + dib.len()).ok()?;
    let pixeles = (CABECERA_DE_ARCHIVO_BMP as u32)
        .checked_add(cabecera)?
        .checked_add(mascaras)?
        .checked_add(colores.checked_mul(BYTES_POR_COLOR)?)?;
    if pixeles > total {
        return None;
    }
    let mut bmp = Vec::with_capacity(total as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixeles.to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}
