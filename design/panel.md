# Panel de better-clipboard: diseño para implementar

Los dibujos están en `better-clipboard.pen`, que no se versiona: queda en el disco de quien diseña. Los colores que cambian respecto del tema por defecto, en `tema.json`.

| Página del `.pen` | Qué tiene |
| --- | --- |
| `00 · Sistema` | Piezas con todos sus estados: `Fila`, `Filtro`, `Botón`, `Botón de ícono`, `Ítem de menú`, `Acción del pie`, `Búsqueda`, `Tecla` |
| `01 · Panel` | 19 pantallas, cada una en oscuro y claro: `01A · Uso diario`, `01B · Vista previa y borrado`, `01C · Vacíos, avisos y errores` |
| `02 · Comportamiento` | `02A · Medidas`, `02B · Dónde aparece`, `02C · Teclado` |

El `.pen` usa Open Sans porque pen.dev no tiene Segoe UI. En la app va la fuente del tema (`.SystemUIFont`, que en Windows es Segoe UI).

## Decisiones

- **Cada ítem se ve como lo que es.** El texto es texto, la imagen es su miniatura, y solo los archivos llevan ícono. No hay una columna de íconos de tipo: en una lista casi toda de texto repetiría el mismo dibujo.
- **Dos renglones por fila: qué es, y de dónde vino y cuándo.** Entran 6 filas y media donde Windows muestra 3 y media. Una fila de un renglón mostraría 9, pero deja afuera la app y la hora.
- **Sin título ni X.** La primera fila es la búsqueda, que ya está escuchando. Se cierra con Esc, con otro Win+V o con un clic afuera.
- **Los fijados no van arriba de Todo.** Con cinco fijados, lo recién copiado quedaría fuera de la vista. Tienen su filtro, a un Tab, con orden fijo: el primero que se fijó queda primero, así `Ctrl+2` pega siempre lo mismo.
- **Borrar uno no pregunta y se deshace. Borrar el historial pregunta y no se deshace.**
- **Sin pestañas de emojis, GIF ni símbolos.** Siguen en Win+. (punto), que esta app no toca.
- **Nada se anima al abrir, mover, filtrar o buscar.** Es una herramienta de teclado que se usa decenas de veces por día.

## Estructura

El área útil mide 352 × 400 px lógicos. La ventana tiene que ser más grande: Windows le deja un marco invisible de 8 px a la izquierda, a la derecha y abajo. Pidiendo 352 × 400, el panel queda de 336 × 392. Se calcula restando `GetClientRect` a `GetWindowRect`, y la posición se corre lo mismo.

| Zona | Alto | Componente de GPUI Kit |
| --- | ---: | --- |
| Búsqueda | 40 | Composición propia. No es `Input`: sin foco no recibe teclas. Ícono `Search`, texto `text_sm`, cursor de 1 px en `caret`, quieto. Con texto, aparece la X para vaciarla |
| Filtros | 32 (24 + 8 abajo) | `Button` `ghost().small()` con `selected`, texto `text_xs`, separados 4. Sin elegir, el texto va en `muted_foreground` |
| Línea | 1 | `border` |
| Lista | 294 | `v_virtual_list`: las filas miden distinto, `uniform_list` no sirve. Relleno 4 arriba y 8 a los lados |
| Línea | 1 | `border` |
| Pie | 32 | `Button` `ghost().small()` con `Kbd::label` y verbo en `text_xs`, `muted_foreground` |

Ejes: los fondos arrancan en 8 y terminan en 344. Textos e íconos arrancan en 16 y terminan en 336. La barra de desplazamiento va contra el borde de la ventana.

Las medidas son relación con la letra base de 16: usar `h_10`, `h_8`, `h_11`, `h_14`, `px_2`, `gap_1`, no `px(...)`.

### Fila

`ListItem` con `rounded(radius)`, relleno 4 vertical y 8 horizontal.

| Tipo | Alto | Primer renglón (`text_sm`, `foreground`) | Segundo renglón (`text_xs`, `muted_foreground`) |
| --- | ---: | --- | --- |
| Texto | 44 | El resumen, en una línea, con puntos suspensivos | `Microsoft Word · hace 2 min` |
| Texto con formato | 44 | Igual | `Microsoft Word · hace 2 min · con formato` |
| Imagen | 56 | `Imagen 1920×1080`, a 12 de la miniatura | Igual que texto |
| Archivos | 44 | Ícono `File` o `Files` de 16 y el resumen actual | `Explorador de archivos · hace 1 h` |

- **Miniatura:** 84 × 48, entera y sin recortar, fondo `muted`, borde `border` de 1 px, radio `radius.half()`.
- **Fijado:** ícono `Pin` de 12 en `foreground` al principio del segundo renglón. Se ve en cualquier filtro.
- **Si no entra**, se recorta la app. La hora y «con formato» no se recortan nunca.
- **Carril derecho de 24 px**, siempre reservado para que el texto no se mueva: vacío en reposo, `…` en la fila elegida y en la que está bajo el mouse, número con Ctrl apretada.

| Estado | Cómo se ve |
| --- | --- |
| Reposo | Sin fondo |
| Bajo el mouse | `list_hover`. No cambia la elegida ni el pie |
| Elegida | `list_active` y borde de 1 px `list_active_border`. `ListItem` pinta solo el fondo: el borde se agrega |
| Menú abierto | El `…` queda en `secondary_active` hasta que se cierra |

`Pin` y `Files` no están entre los íconos incluidos por defecto: `icon_assets!(IconosPropios, [Pin, Files])` compuesto con `Assets`.

## Estados

| Pantalla | Cuándo | Qué hace Enter |
| --- | --- | --- |
| Al abrir | Win+V. Filtro Todo, búsqueda vacía, lista arriba, primera fila elegida. Nada se recuerda de la vez anterior | Pega y cierra |
| Buscando | Hay texto en la búsqueda. Coincidencias en `list_highlight` y seminegrita | Pega |
| Sin resultados | Con filtro: «Nada con «azulejo» en Imágenes» y cuántos hay afuera. Sin filtro: «Nada con «azulejo»», «Se busca en el texto, los nombres de archivo y la app de origen.» y el botón `Borrar la búsqueda` | Lo del botón |
| Nada fijado | Filtro Fijados vacío | Nada |
| Filtro vacío | «No hay imágenes en el historial», «No hay archivos en el historial», «No hay textos en el historial», con el botón `Ver todo` | Vuelve a Todo |
| Primera vez | Historial vacío. Sin búsqueda, filtros ni pie | Nada |
| Con Ctrl apretada | Mientras se mantiene. Los números y el pie cambian juntos | — |
| Ver | Flecha derecha. Ocupa todo el panel | Pega lo que se ve |
| Recién borrado | 8 segundos en el pie, o hasta otra acción que lo use. Ctrl+Z sirve hasta cerrar el panel aunque el aviso ya no esté | Pega la nueva elegida |
| Borrar historial | Pregunta con la cantidad exacta. Empieza en `Cancelar` | El botón marcado. **Con `AlertDialog` hay que poner `keyboard(false)`**, ver «Menú y diálogo sin foco» |
| La última copia no está | La copia actual no se pudo guardar. Avisa arriba de la lista | Pega la elegida |
| No se pudo pegar | Falló la escritura del portapapeles. El panel sigue abierto | Reintenta |
| Historial ilegible | No se pudo abrir o leer la base | Reintenta |
| Sin miniatura todavía | Silueta `skeleton` del mismo tamaño. No se mueve nada al llegar | Pega |

Después de borrar, se elige la fila que ocupa el mismo lugar; si era la última, la anterior. Si se borra dentro de Ver, se pasa a la siguiente.

Si llega una copia con el panel abierto, entra arriba y la elegida sigue siendo la misma: se guarda por `id`, no por posición.

### Ver

- **Texto:** respeta renglones y sangrías. Hasta 10.000 caracteres; si hay más, al final dice «Se muestran los primeros 10.000 de 84.312 caracteres.». Al pegar va entero.
- **Imagen:** entera, sin agrandar más allá de su tamaño real. Si tarda más de 200 ms, silueta del tamaño final.
- **Archivos:** nombre y carpeta de cada uno. La carpeta se recorta en el medio.
- `↑` `↓` pasan al ítem anterior o siguiente. `RePág`, `AvPág` y la rueda desplazan el contenido.

## Teclado

| Tecla | En la lista | En Ver | En un menú | En la pregunta |
| --- | --- | --- | --- | --- |
| `Enter` | Pega y cierra | Pega y cierra | Ejecuta | Ejecuta el botón marcado |
| `Shift+Enter` | Pega sin formato | Igual | — | — |
| `Ctrl+1` a `Ctrl+9` | Pega esa fila | — | — | — |
| `↑` `↓` | Mueve, sin dar la vuelta | Otro ítem | Mueve | — |
| `RePág` `AvPág` | Una pantalla | Desplaza | — | — |
| `Inicio` `Fin` | Primera, última | Principio, final | — | — |
| `Tab` `Shift+Tab` | Filtro siguiente, anterior, dando la vuelta | — | — | Cambia de botón |
| `→` | Ver | — | — | Cambia de botón |
| `←` | — | Vuelve | — | Cambia de botón |
| Letras, números, signos, espacio | Busca | — | — | — |
| `Retroceso` | Borra una letra | Vuelve | — | — |
| `Ctrl+Retroceso` | Vacía la búsqueda | — | — | — |
| `Supr` | Borra el ítem | Borra el ítem | — | — |
| `Ctrl+Z` | Deshace el último borrado | Igual | — | — |
| `Ctrl+P` | Fija o suelta | Igual | — | — |
| `Menú`, `Shift+F10` | Menú de la fila | — | Cierra | — |
| `Ctrl+Shift+Supr` | Borrar historial… | — | — | — |
| `Esc` | Cierra el panel, aunque haya búsqueda | Vuelve | Cierra el menú | Cancela |
| `Win+V` | Cierra el panel | Cierra el panel | Cierra el panel | Cierra el panel |

- El `—` significa que la tecla se traga y no hace nada. Si el panel dejara pasar `Ctrl+Z` o `Supr`, cambiarían algo en la app de atrás.
- Ctrl, Alt, Shift y Win solas pasan siempre, igual que cualquier combinación que no está en la tabla (`Alt+Tab`, `Ctrl+C`, `Win+D`).
- **AltGr no es Ctrl.** Windows la manda como Ctrl+Alt: en un teclado español, `AltGr+1` escribe `|`. Tiene que ir a la búsqueda, sin mostrar números ni pegar.
- Los números cuentan desde la primera fila entera a la vista, no desde el principio del historial.
- Una tecla mantenida repite en flechas, `RePág`, `AvPág` y `Retroceso`. En `Enter`, `Supr` y `Ctrl+número` cuenta una sola vez.

## Mouse

- Clic pega y cierra. Clic derecho o `…` abre el menú, y esa fila pasa a ser la elegida.
- Menú de la fila: Pegar, Pegar sin formato (solo si tiene), Ver, Fijar o Soltar, Borrar.
- Menú del historial, arriba a la derecha: Borrar historial…, Cerrar better-clipboard.
- El panel puede abrirse justo debajo del mouse: ninguna fila se resalta hasta que el mouse se mueva.
- Clic en la búsqueda no hace nada: ya está escuchando. Cursor de flecha en todo el panel.

## Dónde aparece

1. 8 px debajo del cursor de texto, con el borde izquierdo alineado a él.
2. Si no entra abajo, 8 px por encima del borde **superior** del cursor de texto. Hoy `ventana::esquina` se da vuelta desde el inferior y taparía el renglón donde se escribe.
3. Si no entra a un costado, se corre lo justo. Siempre dentro del área de trabajo del monitor donde está el cursor de texto, con la escala de ese monitor.
4. Sin cursor de texto, igual pero desde el mouse.

En Windows 11 las esquinas redondeadas y la sombra las pone el sistema. En Windows 10 el panel queda recto: no se simulan.

## Movimiento

Un solo caso: al borrar o deshacer, las filas de abajo se deslizan a su lugar en 150 ms con `cubic-bezier(0.23, 1, 0.32, 1)`. Muestra cuál se fue. Se puede seguir usando el teclado mientras tanto. Con animaciones desactivadas en Windows, cambian de una vez.

Descartados: entrada escalonada de filas y transición a Ver (demoran algo que ya está listo), resortes y arrastre (no hay nada que arrastrar).

## Tema

`tema.json` trae solo lo que cambia; lo demás sale del tema por defecto del kit. Se carga con `ThemeRegistry::load_themes_from_str` y sigue al sistema con `Theme::sync_system_appearance`, también si cambia con la app abierta.

- El fondo oscuro sube de `#0A0A0A` a `#171717`: el panel flota sobre apps oscuras y necesita separarse.
- La selección usa un azul más fuerte en los dos temas. El kit limita `list_active` a 20 % de opacidad, así que la diferencia la hace el borde: 4,9:1 en oscuro y 5,2:1 en claro.
- El texto secundario claro baja a `#525252` para leerse sobre la fila elegida (5,9:1).
- En código no va ningún color: todo sale de `cx.theme()`. Las variables del `.pen` se llaman igual que los campos del tema, salvo `secondary_hover`, que es el fondo que `Button::ghost` ya pone solo al pasar el mouse.

## Textos

- **Hora:** `recién` (menos de 1 min), `hace 5 min`, `hace 2 h` (mismo día), `ayer`, `hace 3 días` (hasta 6), `12 dic`, `12 dic 2025` (otro año). Se recalcula al abrir y cada minuto.
- **La hora es la del último uso**, copiado o pegado, porque ese es el orden de la lista.
- **Sin app conocida:** solo la hora. **Sin hora** (ítems viejos): el tipo, `Texto`, `Texto con formato`, `Imagen`, `Archivo`, `Archivos`.
- **Avisos de copia:** `La última copia no se guardó: pesa más de 64 MB.`, `La última copia no se guardó: la app pidió no guardarla.`, `La última copia no se guardó: no se pudo leer.`
- **Singular:** `¿Borrar 1 ítem del historial?`, `El fijado se queda.` Sin fijados, esa frase no va.

Los demás textos son los del `.pen`, tal cual.

## Funciones

### Primera versión

| Función | Por qué entra |
| --- | --- |
| Historial que sobrevive a reinicios | Pedido directo. Ya está en el núcleo |
| Búsqueda al escribir | Con 1000 ítems es la única forma de llegar a uno viejo. El gancho ya recibe las letras |
| Filtro por tipo | Una imagen no se puede buscar por texto: sin filtro no se encuentra |
| Fijar | Dirección, CUIT, alias: lo que se pega siempre. Windows ya lo tiene, sacarlo sería perder |
| Borrar uno, con deshacer | Claves y datos ajenos. Deshacer evita preguntar cada vez |
| Borrar historial | Windows ya lo tiene. Con 1000 ítems guardados pesa más, por eso pregunta |
| Pegar sin formato | Lo que más molesta al pegar de la web en Word o en un mail. Es escribir un formato menos |
| Ver entero | Compensa el renglón único: sin esto no se distinguen dos textos que empiezan igual |
| Ctrl+1 a 9 | Pegar el anterior en dos teclas. Los números aparecen solo con Ctrl, no ensucian |
| App de origen y hora | Es como la gente recuerda una copia: «lo que copié recién de WhatsApp» |
| Cerrar la app | Es residente y no tiene otro lugar desde donde salir |

### Después

| Función | Por qué espera |
| --- | --- |
| Imágenes en grilla | Entran 12 en vez de 5, pero suma otra disposición y flechas en dos ejes |
| Pegar varios seguidos sin cerrar | Útil para formularios. Conviene ver primero cómo se usa el panel |
| Pausar y excluir apps | Las claves de los gestores ya quedan afuera. Falta para el resto |
| Ajustes (topes, atajo, inicio con Windows) | Los valores actuales sirven. Pide una ventana aparte |
| Nombrar los fijados | Tiene sentido con más de diez fijados |
| Escritura con IME en la búsqueda | Límite conocido del gancho. En castellano no hace falta: se busca sin tildes |
| Avisar archivos movidos o borrados | Consultar un disco de red puede colgar el panel |
| Texto dentro de imágenes, edición antes de pegar, sincronizar entre PC | Otro producto. Sincronizar además saca el portapapeles de la máquina |

## Qué le pide al núcleo

### Datos

1. **`usado_ms`**, fecha y hora de la última copia, al guardar y al repetir. Pegar no lo cambia. El contador `usado` sigue dando el orden, así un cambio de reloj no lo rompe.
2. **`app`**, nombre visible de la app de origen: dueño del portapapeles → proceso → `FileDescription` del ejecutable, o su nombre sin `.exe`. Sin dueño, el proceso de la ventana activa. Se toma al llegar `WM_CLIPBOARDUPDATE`, no 50 ms después.
3. **`tipo`**, con el mismo orden que `resumir`: hay texto → texto (con formato si además hay HTML o RTF); si no, archivos; si no, imagen. Se completa en los ítems viejos mirando `formatos.nombre`.
4. **`fijado_ms`**, vacío si no está fijado. Da el orden de Fijados. Los fijados no cuentan para los topes ni se podan. Soltar uno no lo mueve: vuelve a su lugar por fecha de copia y `soltado_ms` lo deja fuera de la poda hasta que se copie de nuevo.
5. **`borrado_ms`**, borrado que se puede deshacer. No aparece en ninguna consulta y se elimina al cerrar el panel y al arrancar. Copiar de nuevo un contenido borrado lo revive: `huella` es única y hoy lo dejaría escondido.
6. **`busqueda`**, en minúsculas y sin tildes: primeros 10.000 caracteres del texto, nombres de archivo y app. Con varias palabras tienen que estar todas. Resultados por uso, no por parecido. Devuelve el fragmento donde coincide si queda fuera del resumen.
7. **Miniaturas** de hasta 168 × 96, generadas en segundo plano al guardar y en tabla aparte.
8. **Listado completo sin contenido** (id, tipo, resumen, app, hora, fijado). `ITEMS_EN_EL_PANEL` en 50 dejaría 950 ítems sin forma de llegar. El contenido se lee al pegar o al ver.
9. **Borrar historial** devuelve la cantidad y usa `PRAGMA secure_delete`: si alguien borra una clave, no tiene que quedar en el archivo.

### Pegado

10. **Pegar sin formato:** escribe solo `CF_UNICODETEXT`. El ítem guardado conserva sus formatos y no se crea otro.
11. **Esperar a que se suelten Shift, Ctrl, Alt y Win** antes de mandar Ctrl+V. Con `Shift+Enter`, hoy llegaría Ctrl+Shift+V a la app.
12. **Avisar el resultado.** Hoy `Panel::confirmar` oculta y después pide el pegado: si falla, nadie se entera. Primero escribir, después ocultar y mandar la tecla. Unos reintentos en 100 ms antes de mostrar el error.
13. **Motivo de la última copia que no se guardó:** muy grande, excluida o ilegible. Se borra con la copia siguiente. No aplica después de Borrar historial.

### Teclado, ventana y vida de la app

14. **Traducir teclas a caracteres** con `ToUnicodeEx` y la distribución de la app activa, sin alterar las teclas muertas de esa app.
15. **Cerrar el panel si cambia la app activa** (`EVENT_SYSTEM_FOREGROUND`), además del clic afuera que ya está.
16. **Cursor de texto en Chrome, Electron y Word:** `GetGUIThreadInfo` no suele verlo. Probar accesibilidad (UI Automation) con tope de 50 ms y, si no, el mouse.
17. **Seguir viva si la base no abre**, con reintento. Hoy `main` termina.
18. **Cerrar better-clipboard:** suelta los ganchos y termina. Win+V vuelve a ser el de Windows.

## Orden sugerido

1. **`usado_ms`, `app` y `tipo` primero, aunque no se vean.** Lo que no se guarda desde hoy no se recupera.
2. Panel con filas, tema, vacíos y errores, posición, y los puntos 8, 11 y 12.
3. Búsqueda, filtros, fijar, borrar con deshacer, borrar historial, Ctrl+número.
4. Miniaturas, Ver y pegar sin formato.

## Menú y diálogo sin foco

Probado en Windows con gpui-kit 0.12, en una app aparte con `WS_EX_NOACTIVATE` y `MA_NOACTIVATE`. Los componentes del kit sirven: se abren, se quedan abiertos, muestran el foco y responden a teclado y clic sin que la ventana pase al frente.

- **`Enter` borra aunque esté marcado Cancelar.** `AlertDialog` ata `Enter` a confirmar en todo el diálogo. Con `.keyboard(false)`, `Enter` acciona el botón marcado. `Esc` deja de andar: lo atiende el panel con `close_dialog`.
- **Mandar bajada y subida.** Los botones se accionan al soltar la tecla. `Window::dispatch_keystroke` manda solo la bajada; después va un `PlatformInput::KeyUp` con `dispatch_event`. Al menú le alcanza la bajada.
- **Las letras atraviesan el menú.** Con el menú abierto, una letra llega al panel y escribiría en la búsqueda. Las teclas se reparten según qué está abierto.
- **Un menú abierto sobrevive a ocultar la ventana.** Al ocultar el panel hay que cerrar menú, diálogo y Ver, o aparecen en el próximo Win+V.
- **El tamaño se cambia fuera de `update`.** Si `SetWindowPos` cambia el tamaño dentro de un `update` de GPUI, el aviso se pierde: la ventana mide 352 y GPUI sigue dibujando para 1424, con lo alineado a la derecha fuera de la vista. Con `show: false`, la primera vez siempre hay cambio, porque la ventana nace con el tamaño que elige Windows.
- **Aspecto.** El diálogo del kit usa letra de 14 en la explicación y un botón de peligro suave. Se acepta tal cual, no hace falta igualarlo al dibujo.

## Riesgos y lo que no se probó

- **Clic físico y gancho.** En esa prueba las teclas y los clics se mandaron directo a la ventana. Tampoco se probó con la pantalla a más de 100 %.
- **Apps como administrador.** Es esperable que el gancho no reciba teclas y Win+V abra el panel de Windows. El diseño no agrega un estado para eso.
- **Truncados.** Medidos con Segoe UI a 14 px: entran unos 45 caracteres. No se vio en un panel real.
- **«con formato»** va a aparecer en casi todo texto copiado de una web, porque el navegador agrega HTML. Es cierto y es justo donde sirve pegar sin formato. Si en uso real molesta, se saca del renglón y queda solo en el pie.
