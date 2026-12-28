use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{Connection, params};

use super::{Filtro, Historial, Tipo, Vista, coincidencias};
use crate::constantes::{FORMATO_ARCHIVOS, FORMATO_HTML, FORMATO_PNG, FORMATO_TEXTO};
pub(crate) use crate::guion::sembrar::{html, texto};
use crate::guion::sembrar::{archivos, hdrop, utf16};
use crate::portapapeles::Formato;

static CONTADOR: AtomicU64 = AtomicU64::new(0);

pub(crate) fn ruta_temporal(nombre: &str) -> PathBuf {
    let numero = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let carpeta = std::env::temp_dir().join(format!(
        "better-clipboard-test-{}-{}-{numero}",
        std::process::id(),
        nombre
    ));
    let _ = std::fs::remove_dir_all(&carpeta);
    std::fs::create_dir_all(&carpeta).expect("crear carpeta temporal");
    carpeta.join("historial.db")
}

fn png_minimo() -> Vec<u8> {
    let mut bytes = vec![0u8; 24];
    bytes[0..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    bytes[16..20].copy_from_slice(&320u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&180u32.to_be_bytes());
    bytes
}

pub(crate) fn archivo(ruta: &str) -> Formato {
    archivos(&[ruta])
}

fn insertar_v1(conexion: &Connection, usado: i64, resumen: &str, formatos: &[(&str, Vec<u8>)]) {
    let huella = format!("huella-{usado}").into_bytes();
    conexion
        .execute(
            "INSERT INTO items (huella, usado, bytes, resumen) VALUES (?1, ?2, 10, ?3)",
            params![huella, usado, resumen],
        )
        .expect("insertar item v1");
    let id = conexion.last_insert_rowid();
    for (orden, (nombre, datos)) in formatos.iter().enumerate() {
        conexion
            .execute(
                "INSERT INTO formatos (item, orden, nombre, datos, comprimido) VALUES (?1, ?2, ?3, ?4, 0)",
                params![id, orden as i64, nombre, datos],
            )
            .expect("insertar formato v1");
    }
}

#[test]
fn migracion_v1_a_v2_clasifica_y_construye_busqueda() {
    let ruta = ruta_temporal("mig-v1");
    {
        let conexion = Connection::open(&ruta).expect("abrir v1");
        conexion
            .execute_batch(
                "CREATE TABLE items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    huella BLOB NOT NULL UNIQUE,
                    usado INTEGER NOT NULL,
                    bytes INTEGER NOT NULL,
                    resumen TEXT NOT NULL
                );
                CREATE TABLE formatos (
                    item INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
                    orden INTEGER NOT NULL,
                    nombre TEXT NOT NULL,
                    datos BLOB NOT NULL,
                    comprimido INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (item, orden)
                );
                PRAGMA user_version = 1;",
            )
            .expect("crear esquema v1");
        insertar_v1(&conexion, 1, "Cañería nueva", &[(FORMATO_TEXTO, utf16("Cañería nueva"))]);
        insertar_v1(
            &conexion,
            2,
            "Presupuesto",
            &[(FORMATO_TEXTO, utf16("Presupuesto")), (FORMATO_HTML, b"<b>Presupuesto</b>\0".to_vec())],
        );
        insertar_v1(&conexion, 3, "plano.pdf", &[(FORMATO_ARCHIVOS, hdrop(&["C:\\Obra\\plano.pdf"]))]);
        insertar_v1(
            &conexion,
            4,
            "2 archivos: a.txt",
            &[(FORMATO_ARCHIVOS, hdrop(&["C:\\a.txt", "C:\\b.txt"]))],
        );
        insertar_v1(&conexion, 5, "Imagen 320×180", &[(FORMATO_PNG, png_minimo())]);
    }

    let historial = Historial::abrir(&ruta).expect("migrar a v2");
    let fichas = historial.listar(Filtro::Todo, "").expect("listar");
    assert_eq!(fichas.len(), 5);
    assert_eq!(
        fichas.iter().map(|ficha| ficha.tipo).collect::<Vec<_>>(),
        vec![Tipo::Imagen, Tipo::Archivos, Tipo::Archivo, Tipo::TextoConFormato, Tipo::Texto]
    );
    assert!(fichas.iter().all(|ficha| ficha.usado_ms.is_none() && ficha.app.is_none()));
    assert_eq!(historial.listar(Filtro::Todo, "cañeria").expect("buscar").len(), 1);
    assert_eq!(historial.listar(Filtro::Archivos, "b.txt").expect("buscar archivo").len(), 1);

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

#[test]
fn migracion_v0_con_comprimido_ya_creado_abre_y_migra() {
    let ruta = ruta_temporal("mig-v0-comprimido");
    {
        let conexion = Connection::open(&ruta).expect("abrir v0");
        conexion
            .execute_batch(
                "CREATE TABLE items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    huella BLOB NOT NULL UNIQUE,
                    usado INTEGER NOT NULL,
                    bytes INTEGER NOT NULL,
                    resumen TEXT NOT NULL
                );
                CREATE TABLE formatos (
                    item INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
                    orden INTEGER NOT NULL,
                    nombre TEXT NOT NULL,
                    datos BLOB NOT NULL,
                    comprimido INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (item, orden)
                );",
            )
            .expect("crear esquema v0 con comprimido");
        insertar_v1(&conexion, 1, "Texto viejo", &[(FORMATO_TEXTO, utf16("Texto viejo"))]);
    }

    let historial = Historial::abrir(&ruta).expect("migrar desde v0 con comprimido");
    let fichas = historial.listar(Filtro::Todo, "").expect("listar");
    assert_eq!(fichas.len(), 1);
    assert_eq!(fichas[0].resumen, "Texto viejo");

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

#[test]
fn busqueda_sin_tildes_palabras_y_fragmento() {
    let ruta = ruta_temporal("busqueda");
    let mut historial = Historial::abrir(&ruta).expect("abrir");
    let largo = format!("{} presupuesto escondido al final", "texto de relleno ".repeat(20));
    historial.guardar(&[texto("Camión en la esquina")], "Camión en la esquina", Some("WhatsApp")).expect("g1");
    historial.guardar(&[texto(&largo)], &largo[..80], Some("Bloc de notas")).expect("g2");
    historial.guardar(&html("Azulejos y pingüino"), "Azulejos y pingüino", Some("Google Chrome")).expect("g3");

    assert_eq!(historial.listar(Filtro::Todo, "camion whatsapp").expect("b1").len(), 1);
    assert_eq!(historial.listar(Filtro::Todo, "pinguino azulejos").expect("b2").len(), 1);
    let con_fragmento = historial.listar(Filtro::Todo, "escondido").expect("b3");
    assert_eq!(con_fragmento.len(), 1);
    let fragmento = con_fragmento[0].fragmento.as_deref().expect("debe traer fragmento");
    assert!(fragmento.contains("escondido"));
    assert!(fragmento.starts_with('…'));

    let rangos = coincidencias("Árbol y camión", "arbol camion");
    assert_eq!(rangos.len(), 2);
    assert_eq!(&"Árbol y camión"[rangos[0].clone()], "Árbol");
    assert_eq!(&"Árbol y camión"[rangos[1].clone()], "camión");

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

fn sembrar_masivos(ruta: &std::path::Path, cantidad: i64) {
    let conexion = Connection::open(ruta).expect("abrir extra");
    let transaccion = conexion.unchecked_transaction().expect("tx");
    for numero in 0..cantidad {
        let huella = format!("masivo-{numero}").into_bytes();
        let resumen = format!("item-{numero}");
        transaccion
            .execute(
                "INSERT INTO items (huella, usado, bytes, resumen, tipo, busqueda) VALUES (?1, ?2, 16, ?3, 0, ?3)",
                params![huella, 10 + numero, resumen],
            )
            .expect("sembrar");
    }
    transaccion.commit().expect("commit");
}

#[test]
fn fijados_orden_fijo_y_excluidos_de_poda() {
    let ruta = ruta_temporal("poda");
    let mut historial = Historial::abrir(&ruta).expect("abrir");
    let primero = historial.guardar(&[texto("fijado-uno")], "fijado-uno", None).expect("g1").id;
    let segundo = historial.guardar(&[texto("fijado-dos")], "fijado-dos", None).expect("g2").id;
    historial.fijar(primero, true).expect("fijar 1");
    historial.fijar(segundo, true).expect("fijar 2");
    historial.tocar(segundo).expect("tocar 2");

    let fijados = historial.listar(Filtro::Fijados, "").expect("listar fijados");
    assert_eq!(fijados.iter().map(|ficha| ficha.id).collect::<Vec<_>>(), vec![primero, segundo]);

    sembrar_masivos(&ruta, 1002);

    historial.guardar(&[texto("nuevo-dispara-poda")], "nuevo-dispara-poda", None).expect("podar");
    assert_eq!(historial.contar(Filtro::Todo, "").expect("total"), 1002);
    assert_eq!(historial.contar(Filtro::Fijados, "").expect("fijados"), 2);
    assert!(historial.listar(Filtro::Todo, "item-0").expect("podado").is_empty());

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

#[test]
fn soltar_fijado_viejo_sobrevive_a_la_poda() {
    let ruta = ruta_temporal("soltar-viejo");
    let mut historial = Historial::abrir(&ruta).expect("abrir");
    let viejo = historial.guardar(&[texto("fijado-viejo")], "fijado-viejo", None).expect("g1").id;
    historial.fijar(viejo, true).expect("fijar");
    sembrar_masivos(&ruta, 1000);

    historial.fijar(viejo, false).expect("soltar");
    let fichas = historial.listar(Filtro::Todo, "").expect("listar");
    assert_eq!(fichas[0].id, viejo);
    assert!(fichas[0].usado_ms.is_some());

    historial.guardar(&[texto("copia-siguiente")], "copia-siguiente", None).expect("podar");
    assert_eq!(historial.contar(Filtro::Todo, "").expect("total"), 1000);
    assert_eq!(historial.listar(Filtro::Todo, "fijado-viejo").expect("sigue").len(), 1);

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

#[test]
fn borrar_deshacer_revivir_y_borrar_historial_respeta_fijados() {
    let ruta = ruta_temporal("borrado");
    let mut historial = Historial::abrir(&ruta).expect("abrir");
    let fijo = historial.guardar(&[texto("alias.fijo")], "alias.fijo", None).expect("g1").id;
    let normal = historial.guardar(&[texto("linea1\r\nlinea2")], "linea1 linea2", None).expect("g2").id;
    let otro = historial.guardar(&[texto("temporal")], "temporal", None).expect("g3").id;
    historial.fijar(fijo, true).expect("fijar");

    if let Some(Vista::Texto { texto, total }) = historial.vista(normal).expect("vista") {
        assert_eq!(texto, "linea1\nlinea2");
        assert_eq!(total, 13);
    } else {
        panic!("se esperaba Vista::Texto");
    }

    historial.borrar(otro).expect("borrar");
    assert_eq!(historial.contar(Filtro::Todo, "").expect("tras borrar"), 2);
    assert_eq!(historial.deshacer_borrado().expect("deshacer"), Some(otro));
    assert_eq!(historial.contar(Filtro::Todo, "").expect("tras deshacer"), 3);

    historial.borrar(otro).expect("borrar 2");
    let revivido = historial.guardar(&[texto("temporal")], "temporal", None).expect("revivir");
    assert_eq!(revivido.id, otro);
    assert!(!revivido.nuevo);
    assert_eq!(historial.contar(Filtro::Todo, "").expect("revivido"), 3);

    let borrables = historial.borrables().expect("borrables");
    assert_eq!((borrables.items, borrables.fijados), (2, 1));
    assert_eq!(historial.borrar_historial().expect("borrar historial"), 2);
    assert_eq!(historial.contar(Filtro::Todo, "").expect("quedan solo fijados"), 1);
    assert_eq!(historial.listar(Filtro::Todo, "").expect("solo fijo")[0].id, fijo);

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}

#[test]
fn lectura_inicial_no_revive_borrados_ni_crea_items_y_purga_vacia_el_wal() {
    let ruta = ruta_temporal("privacidad-borrado");
    let mut historial = Historial::abrir(&ruta).expect("abrir");
    let viejo = historial.guardar(&[texto("texto-viejo")], "texto-viejo", None).expect("g1").id;
    let clave = historial.guardar(&[texto("clave-privada")], "clave-privada", None).expect("g2").id;

    historial.borrar(clave).expect("borrar clave");
    assert!(!historial.tocar_si_existe(&[texto("clave-privada")]).expect("no revive borrado"));
    historial.purgar_borrados().expect("purgar");
    let wal = ruta.with_extension("db-wal");
    assert_eq!(std::fs::metadata(&wal).map_or(0, |meta| meta.len()), 0);
    assert!(!historial.tocar_si_existe(&[texto("clave-privada")]).expect("no re-inserta purgado"));
    assert!(!historial.tocar_si_existe(&[texto("nunca-copiado")]).expect("no crea nuevo"));
    assert_eq!(historial.contar(Filtro::Todo, "").expect("solo queda uno"), 1);

    historial.guardar(&[texto("mas-reciente")], "mas-reciente", None).expect("g3");
    assert!(historial.tocar_si_existe(&[texto("texto-viejo")]).expect("toca existente"));
    assert_eq!(historial.listar(Filtro::Todo, "").expect("orden")[0].id, viejo);

    let _ = std::fs::remove_dir_all(ruta.parent().expect("carpeta"));
}
