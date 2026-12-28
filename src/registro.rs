use std::fmt::Display;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::textos;

const ARCHIVO: &str = "registro.txt";
const TOPE_DE_BYTES: usize = 256 * 1024;

struct Archivo {
    ruta: PathBuf,
    tope: usize,
}

static DESTINO: OnceLock<Mutex<Archivo>> = OnceLock::new();

fn recortar_al_tope(texto: &str, tope: usize) -> &str {
    if texto.len() <= tope {
        return texto;
    }
    let mut corte = texto.len() - tope;
    while !texto.is_char_boundary(corte) {
        corte += 1;
    }
    if let Some(salto) = texto[corte..].find('\n')
        && corte + salto + 1 < texto.len()
    {
        return &texto[corte + salto + 1..];
    }
    &texto[corte..]
}

impl Archivo {
    fn escribir(&self, linea: &str) {
        let actual = std::fs::metadata(&self.ruta).map_or(0, |meta| meta.len() as usize);
        if actual + linea.len() <= self.tope {
            if let Ok(mut archivo) = OpenOptions::new().create(true).append(true).open(&self.ruta) {
                let _ = archivo.write_all(linea.as_bytes());
            }
            return;
        }
        let mut acumulado = std::fs::read_to_string(&self.ruta).unwrap_or_default();
        acumulado.push_str(linea);
        let recortado = recortar_al_tope(&acumulado, self.tope);
        let _ = std::fs::write(&self.ruta, recortado.as_bytes());
    }
}

pub fn iniciar(carpeta: &Path) {
    let _ = DESTINO.set(Mutex::new(Archivo { ruta: carpeta.join(ARCHIVO), tope: TOPE_DE_BYTES }));
}

pub fn anotar(mensaje: impl Display) {
    let Some(destino) = DESTINO.get() else {
        return;
    };
    let linea = format!("{} {mensaje}\n", textos::marca_de_hora());
    if let Ok(archivo) = destino.lock() {
        archivo.escribir(&linea);
    }
}

#[cfg(test)]
mod pruebas {
    use super::Archivo;
    use crate::textos;

    #[test]
    fn registro_escribe_con_hora_y_respeta_el_tope() {
        let carpeta = std::env::temp_dir().join(format!("better-clipboard-reg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        std::fs::create_dir_all(&carpeta).expect("crear carpeta");
        let archivo = Archivo { ruta: carpeta.join("registro.txt"), tope: 120 };

        for numero in 1..=10 {
            let linea = format!("{} fallo numero {numero}\n", textos::marca_de_hora());
            archivo.escribir(&linea);
        }

        let contenido = std::fs::read_to_string(&archivo.ruta).expect("leer registro");
        assert!(contenido.len() <= 120);
        assert!(contenido.contains("fallo numero 10"));
        assert!(!contenido.contains("fallo numero 1\n"));
        for renglon in contenido.lines() {
            assert_eq!(&renglon[4..5], "-");
            assert_eq!(&renglon[7..8], "-");
            assert_eq!(&renglon[10..11], " ");
            assert_eq!(&renglon[13..14], ":");
            assert_eq!(&renglon[16..17], ":");
        }

        let _ = std::fs::remove_dir_all(&carpeta);
    }
}
