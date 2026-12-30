# better-clipboard

Reemplazo del panel de portapapeles de Windows (`Win+V`), escrito en Rust con GPUI Kit.

Guarda todo lo que copiás en un historial que sobrevive a reinicios y lo pega en la app que estés usando, sin sacarle el foco.

El diseño implementado del panel está documentado en [`design/panel.md`](design/panel.md).

## Qué hace hoy

- Registra cada copia con todos sus formatos: texto, HTML, RTF, imágenes y archivos, junto con la app de origen y la hora de la última copia. El historial va de lo más reciente a lo más viejo y pegar un ítem no lo mueve.
- Guarda el historial en disco (SQLite), hasta 1000 ítems o 512 MB. Las imágenes se comprimen y generan miniaturas en segundo plano.
- No guarda lo que los gestores de contraseñas marcan como privado ni copias mayores a 64 MB, y avisa arriba de la lista cuando la última copia no se guardó.
- `Win+V` abre el panel junto al cursor de texto o del mouse, en tema claro u oscuro según Windows, sin sacar el foco de la app donde estás.
- Permite buscar escribiendo directo (sin tildes, sobre texto, nombres de archivo y app de origen), filtrar por `Todo`, `Fijados`, `Texto`, `Imágenes` y `Archivos`, ver un ítem entero, fijar ítems sin que se poden ni se borren al limpiar el historial, pegar sin formato y borrar con deshacer.

## Teclas

| Tecla | Acción |
| --- | --- |
| `Win+V` | Abre o cierra el panel |
| `↑` `↓` `RePág` `AvPág` `Inicio` `Fin` | Recorre la lista o el contenido en Ver |
| `Enter` | Pega el ítem seleccionado |
| `Shift+Enter` | Pega solo texto plano (cuando el ítem tiene formato) |
| `Ctrl+1` a `Ctrl+9` | Pega directo uno de los ítems a la vista |
| `→` / `←` | Abre o vuelve de la vista completa (`Ver`) |
| `Tab` / `Shift+Tab` | Cambia de filtro |
| `Ctrl+P` | Fija o suelta el ítem seleccionado |
| `Supr` / `Ctrl+Z` | Borra el ítem seleccionado / deshace el último borrado |
| `Ctrl+Shift+Supr` | Abre la confirmación para borrar el historial no fijado |
| `Menú` / `Shift+F10` | Abre el menú de acciones de la fila |
| `Esc` | Cierra el diálogo/menú, vuelve de Ver, limpia la búsqueda o cierra el panel |

También se puede pegar con clic, abrir los menús con el mouse y cerrar el panel haciendo clic afuera.

## Cómo compilarlo

Hace falta Windows 10 u 11, [Rust](https://rustup.rs) y las herramientas de compilación de Visual Studio con C++. La versión de Rust la fija `rust-toolchain.toml` y `rustup` la instala sola.

```powershell
cargo build --release --locked
```

El ejecutable queda en `target\release\better-clipboard.exe`. La primera compilación tarda unos minutos.

## Instalación y arranque con Windows

1. Copiá `target\release\better-clipboard.exe` a una carpeta fija, por ejemplo `%LOCALAPPDATA%\Programs\better-clipboard\`.
2. Hacé doble clic en el ejecutable: arranca sin ventana de consola y evita abrir una segunda copia si ya está corriendo.
3. Para que arranque solo con Windows, creá un acceso directo a `better-clipboard.exe` dentro de la carpeta Inicio (`Win+R` → `shell:startup`).

## Cómo cerrarla y dónde están los datos

- **Cerrar:** abrí el panel con `Win+V`, tocá el menú `…` arriba a la derecha y elegí `Cerrar better-clipboard`.
- **Historial:** `%LOCALAPPDATA%\better-clipboard\historial.db` (podés usar otra carpeta con la variable de entorno `BETTER_CLIPBOARD_DATOS`). Para empezar de cero, cerrá la app y borrá esa carpeta.
- **Registro de errores:** `%LOCALAPPDATA%\better-clipboard\registro.txt` (solo guarda fallos con fecha y hora y se recorta al pasar el tope; nunca escribe contenido copiado).

## Qué falta y qué sigue sin probar en Windows real

### Pendientes conocidos

- Ícono en la bandeja del sistema e instalador automático.
- Pegar en apps abiertas como administrador.

### Sin verificar todavía en escritorio real de Windows

El panel completo se verificó con pruebas sin ventana (teclado, búsqueda, migración, fijados y borrado) y con capturas fuera de pantalla en claro y oscuro (`--guion`). Todavía falta correr la prueba de integración real en Windows para:

- Ganchos globales reales de teclado, mouse y foco entre aplicaciones.
- Captura real del portapapeles (`CF_DIBV5`, HTML, archivos, texto) y lectura de app de origen (`GetFileVersionInfoW`).
- Pegado real en una app destino (`Ctrl+V`, `Shift+Enter`, `Ctrl+1` a `9`) y aborto si cambia la ventana activa.
- Detección de posición del cursor de texto vía UI Automation y reubicación cerca del borde inferior.
- Escalas DPI distintas de 100 % y monitores con DPI mixto.

## Licencia

[MIT](LICENSE)
