use std::error::Error;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use image::ImageFormat;

use crate::eventos::{Evento, emitir};
use crate::historial::{Codificacion, Historial, Miniatura, Vista};
use crate::registro;

const ANCHO_MAXIMO: u32 = 168;
const ALTO_MAXIMO: u32 = 96;

fn generar(historial: &Historial, id: i64) -> Result<(), Box<dyn Error>> {
    let Some(Vista::Imagen { codificacion, datos, .. }) = historial.vista(id)? else {
        return Ok(());
    };
    let formato = match codificacion {
        Codificacion::Png => ImageFormat::Png,
        Codificacion::Bmp => ImageFormat::Bmp,
    };
    let mut imagen = image::load_from_memory_with_format(&datos, formato)?;
    if imagen.width() > ANCHO_MAXIMO || imagen.height() > ALTO_MAXIMO {
        imagen = imagen.thumbnail(ANCHO_MAXIMO, ALTO_MAXIMO);
    }
    let mut png = Vec::new();
    imagen.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
    let miniatura = Miniatura { ancho: imagen.width(), alto: imagen.height(), png };
    historial.guardar_miniatura(id, &miniatura)?;
    emitir(Evento::MiniaturaLista(id));
    Ok(())
}

fn atender(ruta: PathBuf, pedidos: Receiver<i64>) {
    let mut historial: Option<Historial> = None;
    for id in pedidos {
        if historial.is_none() {
            historial = Historial::abrir(&ruta)
                .inspect_err(|error| {
                    registro::anotar(format!("las miniaturas no pudieron abrir el historial: {error}"));
                })
                .ok();
        }
        let Some(abierto) = &historial else {
            continue;
        };
        if let Err(error) = generar(abierto, id) {
            registro::anotar(format!("no se pudo generar la miniatura del ítem {id}: {error}"));
        }
    }
}

pub fn lanzar(ruta: PathBuf) -> Sender<i64> {
    let (pedir, pedidos) = mpsc::channel();
    thread::spawn(move || atender(ruta, pedidos));
    pedir
}
