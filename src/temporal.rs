use std::path::{Path, PathBuf};

pub struct CarpetaTemporal {
    ruta: PathBuf,
}

impl CarpetaTemporal {
    pub fn crear(nombre: impl AsRef<Path>) -> std::io::Result<Self> {
        let ruta = std::env::temp_dir().join(nombre);
        let _ = std::fs::remove_dir_all(&ruta);
        std::fs::create_dir_all(&ruta)?;
        Ok(Self { ruta })
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    pub fn archivo(&self, nombre: &str) -> PathBuf {
        self.ruta.join(nombre)
    }
}

impl Drop for CarpetaTemporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ruta);
    }
}
