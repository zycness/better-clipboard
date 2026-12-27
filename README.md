# better-clipboard

Reemplazo del panel de portapapeles de Windows (`Win+V`), escrito en Rust con GPUI Kit.

Guarda todo lo que copiás en un historial que sobrevive a reinicios y lo pega en la app que estés usando, sin sacarle el foco.

> Está en desarrollo. El núcleo funciona; el panel es provisorio y el diseño final está en [`design/panel.md`](design/panel.md).

## Qué hace hoy

- Registra cada copia con todos sus formatos: texto, HTML, RTF, imágenes y archivos.
- Guarda el historial en disco, hasta 1000 ítems o 512 MB. Las imágenes se comprimen.
- No guarda lo que los gestores de contraseñas marcan como privado.
- `Win+V` abre un panel con los 50 ítems más recientes, junto al cursor.
- El panel no toma el foco: lo que pegás cae en la app donde estabas.

## Teclas

| Tecla | Acción |
| --- | --- |
| `Win+V` | Abre o cierra el panel |
| `↑` `↓` | Cambia el ítem seleccionado |
| `Enter` | Pega el ítem seleccionado |
| `Esc` | Cierra el panel |

También se puede pegar con un clic sobre el ítem y cerrar con un clic fuera del panel.

## Cómo compilarlo

Hace falta Windows 10 u 11, [Rust](https://rustup.rs) y las herramientas de compilación de Visual Studio con C++. La versión de Rust la fija `rust-toolchain.toml` y `rustup` la instala sola.

```powershell
cargo build --release
```

El ejecutable queda en `target\release\better-clipboard.exe`. La primera compilación tarda unos minutos.

## Cómo usarlo

Abrí el ejecutable desde una consola y dejalo corriendo. `Ctrl+C` lo cierra.

El historial se guarda en `%LOCALAPPDATA%\better-clipboard\historial.db`. Para empezar de cero, cerrá la app y borrá esa carpeta.

## Lo que todavía falta

- Búsqueda, miniaturas, ítems fijados y borrado desde el panel.
- Arrancar con Windows, ícono en la bandeja e instalador.
- Pegar en apps abiertas como administrador.
- El panel provisorio corta el texto largo sin puntos suspensivos.

Solo se probó en Windows 11.

## Licencia

[MIT](LICENSE)
