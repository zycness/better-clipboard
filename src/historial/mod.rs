mod busqueda;
mod constantes;
mod esquema;
#[cfg(test)]
pub(crate) mod pruebas;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Result, TransactionBehavior, params, params_from_iter};

pub use busqueda::coincidencias;

use busqueda::{buscable, contenido, normalizar, palabras, plegar, recortar_alrededor};
use constantes::{
    AJUSTES, BORRAR, BORRAR_A_LA_VISTA, BORRAR_NO_FIJADOS, BUSCAR_HUELLA, CAMBIAR_APP,
    COLUMNAS_DE_LA_FICHA, CONTAR_BORRABLES, DESHACER_BORRADO, ESPERA_SI_ESTA_OCUPADA,
    EXISTE_EL_ITEM, FIJAR, FORMATO_DEL_ITEM, FORMATOS_DEL_ITEM, GUARDAR_MINIATURA,
    INSERTAR_FORMATO, INSERTAR_ITEM, MINIATURA, PODAR, PURGAR_BORRADOS, REPETIR, SOLTAR,
    TIPO_DEL_ITEM, TOCAR, TOCAR_HUELLA, TOPE_DE_BYTES, TOPE_DE_CARACTERES, TOPE_DE_ITEMS,
    VACIAR_EL_DIARIO, VISIBLE_EN_RESUMEN,
};
use esquema::{
    bmp_desde_dib, consulta_de_fichas, empacar, formato_de, formatos_buscables, huella, migrar,
};
use crate::constantes::{
    FORMATO_ARCHIVOS, FORMATO_DIB, FORMATO_DIBV5, FORMATO_PNG, FORMATO_TEXTO,
};
use crate::portapapeles::Formato;
use crate::registro;
use crate::resumen::{caracteres, clasificar, medida_dib, medida_png, rutas};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Texto,
    TextoConFormato,
    Imagen,
    Archivo,
    Archivos,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filtro {
    Todo,
    Fijados,
    Texto,
    Imagenes,
    Archivos,
}

#[derive(Clone, Debug)]
pub struct Ficha {
    pub id: i64,
    pub tipo: Tipo,
    pub resumen: String,
    pub app: Option<String>,
    pub usado_ms: Option<i64>,
    pub fijado: bool,
    pub fragmento: Option<String>,
}

pub struct Miniatura {
    pub ancho: u32,
    pub alto: u32,
    pub png: Vec<u8>,
}

pub enum Codificacion {
    Png,
    Bmp,
}

pub enum Vista {
    Texto { texto: String, total: usize },
    Imagen { ancho: u32, alto: u32, codificacion: Codificacion, datos: Vec<u8> },
    Archivos(Vec<PathBuf>),
}

pub struct Item {
    pub formatos: Vec<Formato>,
}

pub struct Borrables {
    pub items: usize,
    pub fijados: usize,
}

pub struct Guardado {
    pub id: i64,
    pub nuevo: bool,
}

pub struct Historial {
    conexion: Connection,
}

impl Tipo {
    pub(super) fn codigo(self) -> i64 {
        match self {
            Tipo::Texto => 0,
            Tipo::TextoConFormato => 1,
            Tipo::Imagen => 2,
            Tipo::Archivo => 3,
            Tipo::Archivos => 4,
        }
    }

    fn de_codigo(codigo: i64) -> Self {
        match codigo {
            1 => Tipo::TextoConFormato,
            2 => Tipo::Imagen,
            3 => Tipo::Archivo,
            4 => Tipo::Archivos,
            _ => Tipo::Texto,
        }
    }
}

impl Filtro {
    pub(super) fn condicion(self) -> String {
        let tipos = |primero: Tipo, segundo: Tipo| {
            format!(" AND tipo IN ({}, {})", primero.codigo(), segundo.codigo())
        };
        match self {
            Filtro::Todo => String::new(),
            Filtro::Fijados => " AND fijado_ms IS NOT NULL".to_owned(),
            Filtro::Texto => tipos(Tipo::Texto, Tipo::TextoConFormato),
            Filtro::Imagenes => tipos(Tipo::Imagen, Tipo::Imagen),
            Filtro::Archivos => tipos(Tipo::Archivo, Tipo::Archivos),
        }
    }

    fn orden(self) -> &'static str {
        match self {
            Filtro::Fijados => " ORDER BY fijado_ms, id",
            _ => " ORDER BY usado DESC",
        }
    }
}

fn ahora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |pasado| pasado.as_millis() as i64)
}

impl Historial {
    pub fn abrir(ruta: &Path) -> Result<Self> {
        let mut conexion = Connection::open(ruta)?;
        conexion.busy_timeout(ESPERA_SI_ESTA_OCUPADA)?;
        conexion.execute_batch(AJUSTES)?;
        migrar(&mut conexion)?;
        Ok(Self { conexion })
    }

    pub fn listar(&self, filtro: Filtro, busqueda: &str) -> Result<Vec<Ficha>> {
        let palabras = palabras(busqueda);
        let mut texto = consulta_de_fichas(COLUMNAS_DE_LA_FICHA, filtro, palabras.len());
        texto.push_str(filtro.orden());
        let mut consulta = self.conexion.prepare_cached(&texto)?;
        let mut fichas = consulta
            .query_map(params_from_iter(&palabras), |fila| {
                Ok(Ficha {
                    id: fila.get(0)?,
                    tipo: Tipo::de_codigo(fila.get(1)?),
                    resumen: fila.get(2)?,
                    app: fila.get(3)?,
                    usado_ms: fila.get(4)?,
                    fijado: fila.get(5)?,
                    fragmento: None,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        if !palabras.is_empty() {
            for ficha in &mut fichas {
                ficha.fragmento = self.fragmento(ficha, &palabras)?;
            }
        }
        Ok(fichas)
    }

    pub fn contar(&self, filtro: Filtro, busqueda: &str) -> Result<usize> {
        let palabras = palabras(busqueda);
        let texto = consulta_de_fichas("SELECT COUNT(*)", filtro, palabras.len());
        let mut consulta = self.conexion.prepare_cached(&texto)?;
        let cantidad: i64 = consulta.query_row(params_from_iter(&palabras), |fila| fila.get(0))?;
        Ok(cantidad as usize)
    }

    pub fn miniatura(&self, id: i64) -> Result<Option<Miniatura>> {
        self.conexion
            .prepare_cached(MINIATURA)?
            .query_row([id], |fila| {
                Ok(Miniatura { ancho: fila.get(0)?, alto: fila.get(1)?, png: fila.get(2)? })
            })
            .optional()
    }

    pub fn vista(&self, id: i64) -> Result<Option<Vista>> {
        let codigo: Option<i64> =
            self.conexion.query_row(TIPO_DEL_ITEM, [id], |fila| fila.get(0)).optional()?;
        let Some(codigo) = codigo else {
            return Ok(None);
        };
        match Tipo::de_codigo(codigo) {
            Tipo::Texto | Tipo::TextoConFormato => {
                let datos = self.datos(id, FORMATO_TEXTO)?.unwrap_or_default();
                let mut letras = caracteres(&datos).filter(|&letra| letra != '\r');
                let texto: String = letras.by_ref().take(TOPE_DE_CARACTERES).collect();
                let total = texto.chars().count() + letras.count();
                Ok(Some(Vista::Texto { texto, total }))
            }
            Tipo::Imagen => self.imagen(id),
            Tipo::Archivo | Tipo::Archivos => {
                let datos = self.datos(id, FORMATO_ARCHIVOS)?;
                let rutas = datos.as_deref().and_then(rutas);
                Ok(rutas.map(|rutas| Vista::Archivos(rutas.into_iter().map(PathBuf::from).collect())))
            }
        }
    }

    pub fn fijar(&self, id: i64, fijado: bool) -> Result<()> {
        let consulta = if fijado { FIJAR } else { SOLTAR };
        self.conexion.execute(consulta, params![id, ahora_ms()])?;
        Ok(())
    }

    pub fn borrar(&self, id: i64) -> Result<()> {
        self.conexion.execute(BORRAR, params![id, ahora_ms()]).map(|_| ())
    }

    pub fn deshacer_borrado(&self) -> Result<Option<i64>> {
        self.conexion.query_row(DESHACER_BORRADO, [], |fila| fila.get(0)).optional()
    }

    pub fn purgar_borrados(&self) -> Result<()> {
        if self.conexion.execute(PURGAR_BORRADOS, [])? > 0 {
            self.vaciar_el_diario();
        }
        Ok(())
    }

    pub fn borrables(&self) -> Result<Borrables> {
        let (todos, fijados): (i64, i64) = self
            .conexion
            .query_row(CONTAR_BORRABLES, [], |fila| Ok((fila.get(0)?, fila.get(1)?)))?;
        Ok(Borrables { items: (todos - fijados) as usize, fijados: fijados as usize })
    }

    pub fn borrar_historial(&self) -> Result<usize> {
        let borrados = self.conexion.execute(BORRAR_A_LA_VISTA, [])?;
        self.conexion.execute(BORRAR_NO_FIJADOS, [])?;
        self.vaciar_el_diario();
        Ok(borrados)
    }

    fn vaciar_el_diario(&self) {
        match self.conexion.query_row(VACIAR_EL_DIARIO, [], |fila| fila.get::<_, i64>(0)) {
            Ok(0) => {}
            Ok(n) => registro::anotar(format!("el diario del historial quedó ocupado al vaciarlo ({n})")),
            Err(error) => registro::anotar(format!("no se pudo vaciar el diario del historial: {error}")),
        }
    }

    pub fn guardar(
        &mut self,
        formatos: &[Formato],
        resumen: &str,
        app: Option<&str>,
    ) -> Result<Guardado> {
        let huella = huella(formatos);
        let ahora = ahora_ms();
        let transaccion =
            self.conexion.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existente: Option<(i64, Option<String>)> = transaccion
            .query_row(BUSCAR_HUELLA, [&huella], |fila| Ok((fila.get(0)?, fila.get(1)?)))
            .optional()?;
        let guardado = if let Some((id, app_anterior)) = existente {
            transaccion.execute(REPETIR, params![id, ahora])?;
            if app.is_some() && app != app_anterior.as_deref() {
                transaccion.execute(CAMBIAR_APP, params![id, app, buscable(formatos, app)])?;
            }
            Guardado { id, nuevo: false }
        } else {
            let empacados = formatos.iter().map(empacar).collect::<Result<Vec<_>>>()?;
            let bytes: usize = empacados.iter().map(|(datos, _)| datos.len()).sum();
            transaccion.execute(
                INSERTAR_ITEM,
                params![
                    huella,
                    bytes as i64,
                    resumen,
                    ahora,
                    app,
                    clasificar(formatos).codigo(),
                    buscable(formatos, app)
                ],
            )?;
            let id = transaccion.last_insert_rowid();
            for (orden, (formato, (datos, comprimido))) in
                formatos.iter().zip(&empacados).enumerate()
            {
                transaccion.execute(
                    INSERTAR_FORMATO,
                    params![id, orden as i64, formato.nombre, datos.as_ref(), comprimido],
                )?;
            }
            transaccion.execute(PODAR, [TOPE_DE_ITEMS, TOPE_DE_BYTES])?;
            Guardado { id, nuevo: true }
        };
        transaccion.commit()?;
        Ok(guardado)
    }

    pub fn item(&self, id: i64) -> Result<Option<Item>> {
        let encontrado: Option<i64> =
            self.conexion.query_row(EXISTE_EL_ITEM, [id], |fila| fila.get(0)).optional()?;
        if encontrado.is_none() {
            return Ok(None);
        }
        let mut consulta = self.conexion.prepare(FORMATOS_DEL_ITEM)?;
        let formatos = consulta.query_map([id], formato_de)?.collect::<Result<Vec<_>>>()?;
        Ok(Some(Item { formatos }))
    }

    pub fn tocar(&self, id: i64) -> Result<()> {
        self.conexion.execute(TOCAR, params![id, ahora_ms()]).map(|_| ())
    }

    pub fn tocar_si_existe(&self, formatos: &[Formato]) -> Result<bool> {
        let huella = huella(formatos);
        Ok(self.conexion.execute(TOCAR_HUELLA, params![huella, ahora_ms()])? > 0)
    }

    pub fn guardar_miniatura(&self, id: i64, miniatura: &Miniatura) -> Result<()> {
        self.conexion
            .execute(GUARDAR_MINIATURA, params![id, miniatura.ancho, miniatura.alto, miniatura.png])
            .map(|_| ())
    }

    pub fn imagenes_sin_miniatura(&self) -> Result<Vec<i64>> {
        let texto = format!(
            "SELECT id FROM items WHERE tipo = {} AND id NOT IN (SELECT item FROM miniaturas) \
             ORDER BY usado DESC",
            Tipo::Imagen.codigo()
        );
        let mut consulta = self.conexion.prepare(&texto)?;
        consulta.query_map([], |fila| fila.get(0))?.collect()
    }

    fn datos(&self, id: i64, nombre: &str) -> Result<Option<Vec<u8>>> {
        let formato = self
            .conexion
            .query_row(FORMATO_DEL_ITEM, params![id, nombre], formato_de)
            .optional()?;
        Ok(formato.map(|formato| formato.datos))
    }

    fn imagen(&self, id: i64) -> Result<Option<Vista>> {
        if let Some(datos) = self.datos(id, FORMATO_PNG)? {
            let medida = medida_png(&datos);
            return Ok(medida.map(|(ancho, alto)| Vista::Imagen {
                ancho,
                alto,
                codificacion: Codificacion::Png,
                datos,
            }));
        }
        let dib = match self.datos(id, FORMATO_DIBV5)? {
            Some(dib) => Some(dib),
            None => self.datos(id, FORMATO_DIB)?,
        };
        Ok(dib.and_then(|dib| {
            let (ancho, alto) = medida_dib(&dib)?;
            let datos = bmp_desde_dib(&dib)?;
            Some(Vista::Imagen { ancho, alto, codificacion: Codificacion::Bmp, datos })
        }))
    }

    fn fragmento(&self, ficha: &Ficha, palabras: &[String]) -> Result<Option<String>> {
        if ficha.tipo == Tipo::Imagen {
            return Ok(None);
        }
        let visible: String = ficha.resumen.chars().take(VISIBLE_EN_RESUMEN).collect();
        let resumen = normalizar(&visible);
        let ausentes: Vec<&String> =
            palabras.iter().filter(|palabra| !resumen.contains(palabra.as_str())).collect();
        if ausentes.is_empty() {
            return Ok(None);
        }
        let contenido = contenido(&formatos_buscables(&self.conexion, ficha.id)?);
        let plegado = plegar(&contenido);
        Ok(ausentes
            .into_iter()
            .find_map(|palabra| recortar_alrededor(&contenido, &plegado, palabra)))
    }
}
