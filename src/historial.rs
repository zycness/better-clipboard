use std::borrow::Cow;
use std::path::Path;

use rusqlite::types::Type;
use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use sha2::{Digest, Sha256};

use crate::constantes::{FORMATO_DIB, FORMATO_DIBV5};
use crate::portapapeles::Formato;

const TOPE_DE_ITEMS: i64 = 1000;
const TOPE_DE_BYTES: i64 = 512 * 1024 * 1024;
const NIVEL_DE_COMPRESION: i32 = 3;
const VERSION_DEL_ESQUEMA: i64 = 1;
const COLUMNA_DE_DATOS: usize = 1;

const ESQUEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA foreign_keys = ON;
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
const TOCAR: &str =
    "UPDATE items SET usado = (SELECT MAX(usado) + 1 FROM items) WHERE id = ?1";
const INSERTAR_ITEM: &str = "
    INSERT INTO items (huella, usado, bytes, resumen)
    VALUES (?1, (SELECT COALESCE(MAX(usado), 0) + 1 FROM items), ?2, ?3)
";
const AGREGAR_COMPRESION: &str = "
    ALTER TABLE formatos ADD COLUMN comprimido INTEGER NOT NULL DEFAULT 0;
    PRAGMA user_version = 1;
";
const INSERTAR_FORMATO: &str =
    "INSERT INTO formatos (item, orden, nombre, datos, comprimido) VALUES (?1, ?2, ?3, ?4, ?5)";
const PODAR: &str = "
    DELETE FROM items WHERE id IN (
        SELECT id FROM (
            SELECT id,
                   ROW_NUMBER() OVER por_uso AS puesto,
                   SUM(bytes) OVER por_uso AS acumulado
            FROM items
            WINDOW por_uso AS (ORDER BY usado DESC)
        )
        WHERE puesto > ?1 OR acumulado > ?2
    )
";
const RECIENTES: &str = "SELECT id, resumen FROM items ORDER BY usado DESC LIMIT ?1";
const RESUMEN_DEL_ITEM: &str = "SELECT resumen FROM items WHERE id = ?1";
const FORMATOS_DEL_ITEM: &str =
    "SELECT nombre, datos, comprimido FROM formatos WHERE item = ?1 ORDER BY orden";

pub struct Historial {
    conexion: Connection,
}

pub struct Item {
    pub resumen: String,
    pub formatos: Vec<Formato>,
}

fn huella(formatos: &[Formato]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for formato in formatos {
        hash.update(formato.nombre.as_bytes());
        hash.update([0]);
        hash.update((formato.datos.len() as u64).to_le_bytes());
        hash.update(&formato.datos);
    }
    hash.finalize().to_vec()
}

fn empacar(formato: &Formato) -> Result<(Cow<'_, [u8]>, bool)> {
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

impl Historial {
    pub fn abrir(ruta: &Path) -> Result<Self> {
        let conexion = Connection::open(ruta)?;
        conexion.execute_batch(ESQUEMA)?;
        let version: i64 = conexion.query_row("PRAGMA user_version", [], |fila| fila.get(0))?;
        if version < VERSION_DEL_ESQUEMA {
            conexion.execute_batch(AGREGAR_COMPRESION)?;
        }
        Ok(Self { conexion })
    }

    pub fn guardar(&mut self, formatos: &[Formato], resumen: &str) -> Result<bool> {
        let huella = huella(formatos);
        let transaccion = self.conexion.transaction()?;
        let existente: Option<i64> = transaccion
            .query_row("SELECT id FROM items WHERE huella = ?1", [&huella], |fila| fila.get(0))
            .optional()?;
        if let Some(id) = existente {
            transaccion.execute(TOCAR, [id])?;
        } else {
            let empacados = formatos.iter().map(empacar).collect::<Result<Vec<_>>>()?;
            let bytes: usize = empacados.iter().map(|(datos, _)| datos.len()).sum();
            transaccion.execute(INSERTAR_ITEM, params![huella, bytes as i64, resumen])?;
            let id = transaccion.last_insert_rowid();
            for (orden, (formato, (datos, comprimido))) in formatos.iter().zip(&empacados).enumerate() {
                transaccion.execute(
                    INSERTAR_FORMATO,
                    params![id, orden as i64, formato.nombre, datos.as_ref(), comprimido],
                )?;
            }
            transaccion.execute(PODAR, [TOPE_DE_ITEMS, TOPE_DE_BYTES])?;
        }
        transaccion.commit()?;
        Ok(existente.is_none())
    }

    pub fn recientes(&self, limite: i64) -> Result<Vec<(i64, String)>> {
        let mut consulta = self.conexion.prepare(RECIENTES)?;
        consulta
            .query_map([limite], |fila| Ok((fila.get(0)?, fila.get(1)?)))?
            .collect()
    }

    pub fn item(&self, id: i64) -> Result<Option<Item>> {
        let encontrado: Option<String> =
            self.conexion.query_row(RESUMEN_DEL_ITEM, [id], |fila| fila.get(0)).optional()?;
        let Some(resumen) = encontrado else {
            return Ok(None);
        };
        let mut consulta = self.conexion.prepare(FORMATOS_DEL_ITEM)?;
        let formatos = consulta
            .query_map([id], |fila| {
                let datos = desempacar(fila.get(COLUMNA_DE_DATOS)?, fila.get(2)?)?;
                Ok(Formato { nombre: fila.get(0)?, datos })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(Item { resumen, formatos }))
    }

    pub fn tocar(&self, id: i64) -> Result<()> {
        self.conexion.execute(TOCAR, [id]).map(|_| ())
    }
}
