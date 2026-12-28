use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{HSTRING, Result};

const NOMBRE_DEL_MUTEX: &str = r"Local\better-clipboard-instancia-unica";

pub struct InstanciaUnica(HANDLE);

impl InstanciaUnica {
    pub fn tomar() -> Result<Option<Self>> {
        Self::tomar_con_nombre(NOMBRE_DEL_MUTEX)
    }

    fn tomar_con_nombre(nombre: &str) -> Result<Option<Self>> {
        let nombre = HSTRING::from(nombre);
        // SAFETY: CreateMutexW recibe un HSTRING válido terminado en nulo; si ya existía cerramos la manija acá y si es nueva la libera Drop.
        let (manija, ya_existia) = unsafe {
            let manija = CreateMutexW(None, false, &nombre)?;
            let ya_existia = GetLastError() == ERROR_ALREADY_EXISTS;
            (manija, ya_existia)
        };
        if ya_existia {
            // SAFETY: `manija` la acaba de devolver CreateMutexW y no se conserva.
            let _ = unsafe { CloseHandle(manija) };
            return Ok(None);
        }
        Ok(Some(Self(manija)))
    }
}

impl Drop for InstanciaUnica {
    fn drop(&mut self) {
        // SAFETY: `self.0` es una manija de mutex válida propiedad exclusiva de esta instancia.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod pruebas {
    use super::InstanciaUnica;

    #[test]
    fn instancia_unica_bloquea_segunda_toma_y_libera_al_soltar() {
        let nombre = format!(r"Local\better-clipboard-prueba-{}", std::process::id());
        let primera = InstanciaUnica::tomar_con_nombre(&nombre).expect("primera toma");
        assert!(primera.is_some());
        let segunda = InstanciaUnica::tomar_con_nombre(&nombre).expect("segunda toma");
        assert!(segunda.is_none());
        drop(primera);
        let tercera = InstanciaUnica::tomar_con_nombre(&nombre).expect("tercera toma");
        assert!(tercera.is_some());
    }
}
