use std::time::Duration;

pub(super) const TOPE_DE_ITEMS: i64 = 1000;
pub(super) const TOPE_DE_BYTES: i64 = 512 * 1024 * 1024;
pub(super) const ESPERA_SI_ESTA_OCUPADA: Duration = Duration::from_secs(5);
pub(super) const TOPE_DE_CARACTERES: usize = 10_000;
pub(super) const VISIBLE_EN_RESUMEN: usize = 40;

pub(super) const AJUSTES: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA foreign_keys = ON;
    PRAGMA secure_delete = ON;
";
pub(super) const TOCAR: &str = "
    UPDATE items SET usado = (SELECT MAX(usado) + 1 FROM items), usado_ms = ?2 WHERE id = ?1
";
pub(super) const TOCAR_HUELLA: &str = "
    UPDATE items
    SET usado = (SELECT MAX(usado) + 1 FROM items), usado_ms = ?2
    WHERE huella = ?1 AND borrado_ms IS NULL
";
pub(super) const REPETIR: &str = "
    UPDATE items
    SET usado = (SELECT MAX(usado) + 1 FROM items), usado_ms = ?2, borrado_ms = NULL
    WHERE id = ?1
";
pub(super) const CAMBIAR_APP: &str = "UPDATE items SET app = ?2, busqueda = ?3 WHERE id = ?1";
pub(super) const BUSCAR_HUELLA: &str = "SELECT id, app FROM items WHERE huella = ?1";
pub(super) const INSERTAR_ITEM: &str = "
    INSERT INTO items (huella, usado, bytes, resumen, usado_ms, app, tipo, busqueda)
    VALUES (?1, (SELECT COALESCE(MAX(usado), 0) + 1 FROM items), ?2, ?3, ?4, ?5, ?6, ?7)
";
pub(super) const INSERTAR_FORMATO: &str =
    "INSERT INTO formatos (item, orden, nombre, datos, comprimido) VALUES (?1, ?2, ?3, ?4, ?5)";
pub(super) const PODAR: &str = "
    DELETE FROM items WHERE id IN (
        SELECT id FROM (
            SELECT id,
                   ROW_NUMBER() OVER por_uso AS puesto,
                   SUM(bytes) OVER por_uso AS acumulado
            FROM items
            WHERE fijado_ms IS NULL AND borrado_ms IS NULL
            WINDOW por_uso AS (ORDER BY usado DESC)
        )
        WHERE puesto > ?1 OR acumulado > ?2
    )
";
pub(super) const EXISTE_EL_ITEM: &str = "SELECT 1 FROM items WHERE id = ?1";
pub(super) const TIPO_DEL_ITEM: &str = "SELECT tipo FROM items WHERE id = ?1";
pub(super) const FORMATOS_DEL_ITEM: &str =
    "SELECT nombre, datos, comprimido FROM formatos WHERE item = ?1 ORDER BY orden";
pub(super) const FORMATO_DEL_ITEM: &str =
    "SELECT nombre, datos, comprimido FROM formatos WHERE item = ?1 AND nombre = ?2";
pub(super) const COLUMNAS_DE_LA_FICHA: &str =
    "SELECT id, tipo, resumen, app, usado_ms, fijado_ms IS NOT NULL";
pub(super) const FIJAR: &str = "
    UPDATE items
    SET fijado_ms = MAX(?2, (SELECT COALESCE(MAX(fijado_ms), 0) + 1 FROM items))
    WHERE id = ?1 AND fijado_ms IS NULL
";
pub(super) const SOLTAR: &str = "
    UPDATE items
    SET fijado_ms = NULL,
        usado = (SELECT MAX(usado) + 1 FROM items),
        usado_ms = ?2
    WHERE id = ?1 AND fijado_ms IS NOT NULL
";
pub(super) const BORRAR: &str = "
    UPDATE items
    SET borrado_ms = MAX(?2, (SELECT COALESCE(MAX(borrado_ms), 0) + 1 FROM items))
    WHERE id = ?1
";
pub(super) const DESHACER_BORRADO: &str = "
    UPDATE items SET borrado_ms = NULL
    WHERE id = (
        SELECT id FROM items WHERE borrado_ms IS NOT NULL ORDER BY borrado_ms DESC LIMIT 1
    )
    RETURNING id
";
pub(super) const PURGAR_BORRADOS: &str = "DELETE FROM items WHERE borrado_ms IS NOT NULL";
pub(super) const CONTAR_BORRABLES: &str =
    "SELECT COUNT(*), COUNT(fijado_ms) FROM items WHERE borrado_ms IS NULL";
pub(super) const BORRAR_A_LA_VISTA: &str =
    "DELETE FROM items WHERE fijado_ms IS NULL AND borrado_ms IS NULL";
pub(super) const BORRAR_NO_FIJADOS: &str = "DELETE FROM items WHERE fijado_ms IS NULL";
pub(super) const VACIAR_EL_DIARIO: &str = "PRAGMA wal_checkpoint(TRUNCATE)";
pub(super) const MINIATURA: &str = "SELECT ancho, alto, png FROM miniaturas WHERE item = ?1";
pub(super) const GUARDAR_MINIATURA: &str =
    "INSERT OR REPLACE INTO miniaturas (item, ancho, alto, png) VALUES (?1, ?2, ?3, ?4)";
