use std::io::Cursor;
use std::path::Path;

use image::{ImageFormat, Rgba, RgbaImage};
use rusqlite::Connection;

use super::constantes::{APP_CHROME, PRESUPUESTO, URL_HABILITACION, URL_PERMISOS};
use crate::constantes::{FORMATO_ARCHIVOS, FORMATO_HTML, FORMATO_PNG, FORMATO_TEXTO};
use crate::historial::{Historial, Miniatura};
use crate::portapapeles::Formato;
use crate::resumen::resumir;

pub(crate) fn utf16(texto: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((texto.len() + 1) * 2);
    for unidad in texto.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&unidad.to_le_bytes());
    }
    bytes
}

pub(crate) fn texto(contenido: &str) -> Formato {
    Formato { nombre: FORMATO_TEXTO.into(), datos: utf16(contenido) }
}

pub(crate) fn html(contenido: &str) -> Vec<Formato> {
    vec![
        texto(contenido),
        Formato { nombre: FORMATO_HTML.into(), datos: format!("<b>{contenido}</b>\0").into_bytes() },
    ]
}

pub(crate) fn hdrop(rutas: &[&str]) -> Vec<u8> {
    let mut bytes = vec![0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
    for ruta in rutas {
        for unidad in ruta.encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&unidad.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes
}

pub(crate) fn archivos(rutas: &[&str]) -> Formato {
    Formato { nombre: FORMATO_ARCHIVOS.into(), datos: hdrop(rutas) }
}

fn es_borde_plano(x: u32, y: u32, ancho: u32, alto: u32) -> bool {
    x < 26 || x >= ancho - 26 || y < 26 || y >= alto - 26
}

fn es_division_plano(x: u32, y: u32, ancho: u32, alto: u32) -> bool {
    let vertical = x > ancho / 2 - 2 && x < ancho / 2 + 2;
    let horizontal = y > alto / 2 - 2 && y < alto / 2 + 2 && x > ancho / 2;
    vertical || horizontal
}

fn png_prueba(ancho: u32, alto: u32) -> Vec<u8> {
    let mut imagen = RgbaImage::from_pixel(ancho, alto, Rgba([245, 245, 245, 255]));
    for y in 20..alto.saturating_sub(20) {
        for x in 20..ancho.saturating_sub(20) {
            if es_borde_plano(x, y, ancho, alto) || es_division_plano(x, y, ancho, alto) {
                imagen.put_pixel(x, y, Rgba([40, 40, 40, 255]));
            }
        }
    }
    let mut salida = Vec::new();
    let _ = imagen.write_to(&mut Cursor::new(&mut salida), ImageFormat::Png);
    salida
}

fn guardar(historial: &mut Historial, formatos: &[Formato], app: Option<&str>) -> Option<i64> {
    let resumen = resumir(formatos);
    historial.guardar(formatos, &resumen, app).ok().map(|guardado| guardado.id)
}

fn limpiar(ruta: &Path) {
    if crate::es_ruta_real(ruta) {
        println!("guion: se negó a tocar el historial real");
        return;
    }
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
        for nombre in ["historial.db", "historial.db-wal", "historial.db-shm"] {
            let _ = std::fs::remove_file(carpeta.join(nombre));
        }
    }
}

fn sembrar_diario(ruta: &Path, con_fijados: bool) {
    limpiar(ruta);
    let Ok(mut historial) = Historial::abrir(ruta) else {
        return;
    };
    let fijo_uno = guardar(&mut historial, &[texto("20-30405060-7")], Some("Microsoft Excel"));
    let fijo_dos =
        guardar(&mut historial, &[texto("Av. Corrientes 1234, piso 5, CABA")], Some("Bloc de notas"));
    let _ = guardar(
        &mut historial,
        &[archivos(&[
            "D:\\Obras\\Corrientes 1234\\Planos\\planos-planta-baja.pdf",
            "D:\\Obras\\Corrientes 1234\\Planos\\planos-primer-piso.pdf",
            "D:\\Obras\\Corrientes 1234\\Planos\\detalle-cocina.dwg",
        ])],
        Some("Explorador de archivos"),
    );
    let _ = guardar(&mut historial, &[texto(URL_HABILITACION)], Some(APP_CHROME));
    let _ = guardar(
        &mut historial,
        &[texto("Quedamos el jueves a las 15 en la obra, llevá el presupuesto final con IVA")],
        Some("WhatsApp"),
    );
    let png = png_prueba(640, 360);
    if let Some(id_img) = guardar(
        &mut historial,
        &[Formato { nombre: FORMATO_PNG.into(), datos: png }],
        Some(APP_CHROME),
    ) {
        let mini = png_prueba(168, 96);
        let _ = historial.guardar_miniatura(id_img, &Miniatura { ancho: 168, alto: 96, png: mini });
    }
    let _ = guardar(&mut historial, &html(PRESUPUESTO), Some("Microsoft Word"));
    if con_fijados {
        if let Some(id) = fijo_dos {
            let _ = historial.fijar(id, true);
        }
        if let Some(id) = fijo_uno {
            let _ = historial.fijar(id, true);
        }
    }
}

fn sembrar_faltan_datos(ruta: &Path) {
    limpiar(ruta);
    let Ok(mut historial) = Historial::abrir(ruta) else {
        return;
    };
    let _ = guardar(&mut historial, &html(URL_PERMISOS), None);
    let _ = guardar(&mut historial, &[texto("obra.palermo.mp")], None);
    let _ = guardar(&mut historial, &[archivos(&["D:\\Obras\\detalle-cocina.dwg"])], None);
    let _ = guardar(&mut historial, &[texto("Quedamos el jueves a las 15 en la obra, llevá los planos")], None);
    let _ = guardar(
        &mut historial,
        &[Formato { nombre: FORMATO_PNG.into(), datos: png_prueba(640, 360) }],
        Some(APP_CHROME),
    );
    if let Ok(conexion) = Connection::open(ruta) {
        let _ = conexion.execute("UPDATE items SET usado_ms = NULL, app = NULL WHERE app IS NULL", []);
    }
}

fn sembrar_solo_texto(ruta: &Path) {
    limpiar(ruta);
    if let Ok(mut historial) = Historial::abrir(ruta) {
        let _ = guardar(&mut historial, &[texto("Primer texto")], Some("Bloc de notas"));
    }
}

fn sembrar_ilegible(ruta: &Path) {
    limpiar(ruta);
    let _ = std::fs::write(ruta, b"no es una base sqlite");
}

fn sembrar_fallo_borrar(ruta: &Path) {
    sembrar_diario(ruta, true);
    if let Ok(conexion) = Connection::open(ruta) {
        let _ = conexion.execute_batch(
            "CREATE TRIGGER impedir_borrado BEFORE DELETE ON items \
             BEGIN SELECT RAISE(ABORT, 'bloqueado'); END;",
        );
    }
}

type Escenario = (&'static str, fn(&Path));

pub(super) fn sembrar(ruta: &Path, escenario: &str) {
    if crate::es_ruta_real(ruta) {
        println!("guion: se negó a tocar el historial real");
        return;
    }
    const ESCENARIOS: [Escenario; 7] = [
        ("vacio", limpiar),
        ("diario", |ruta| sembrar_diario(ruta, true)),
        ("sin_fijados", |ruta| sembrar_diario(ruta, false)),
        ("solo_texto", sembrar_solo_texto),
        ("faltan_datos", sembrar_faltan_datos),
        ("ilegible", sembrar_ilegible),
        ("fallo_borrar", sembrar_fallo_borrar),
    ];
    if let Some((_, ejecutar)) = ESCENARIOS.iter().find(|(clave, _)| *clave == escenario) {
        ejecutar(ruta);
    }
}
