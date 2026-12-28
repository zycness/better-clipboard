#![windows_subsystem = "windows"]

mod constantes;
mod cursor_de_texto;
mod eventos;
mod guion;
mod historial;
mod instancia;
mod miniaturas;
mod nucleo;
mod origen;
mod panel;
mod portapapeles;
mod registro;
mod resumen;
mod teclado;
mod tema;
mod temporal;
mod textos;
mod ventana;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{
    App, AppContext as _, Bounds, Window, WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;

use constantes::{ALTO_DEL_PANEL, ANCHO_DEL_PANEL};
use panel::{Entorno, Inicio, Panel, Windows};
use temporal::CarpetaTemporal;

const CARPETA: &str = "better-clipboard";
const ARCHIVO: &str = "historial.db";
const ENV_DATOS: &str = "BETTER_CLIPBOARD_DATOS";

fn resolver_ruta(ruta: &Path) -> PathBuf {
    if let Ok(canonica) = std::fs::canonicalize(ruta) {
        return canonica;
    }
    if let (Some(padre), Some(nombre)) = (ruta.parent(), ruta.file_name())
        && let Ok(canonica) = std::fs::canonicalize(padre)
    {
        return canonica.join(nombre);
    }
    ruta.to_path_buf()
}

fn normalizar_ruta(ruta: &Path) -> String {
    let texto = resolver_ruta(ruta).to_string_lossy().to_lowercase();
    texto.trim_start_matches(r"\\?\").trim_end_matches(['\\', '/']).replace('/', "\\")
}

pub(crate) fn carpeta_real() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join(CARPETA)
}

pub(crate) fn es_ruta_real(ruta: &Path) -> bool {
    let real = normalizar_ruta(&carpeta_real());
    let objetivo = normalizar_ruta(ruta);
    objetivo == real || objetivo.starts_with(&format!("{real}\\"))
}

struct GuionPendiente {
    archivo: PathBuf,
    temporal: Option<CarpetaTemporal>,
}

fn iniciar_carpeta(carpeta: &Path) {
    let fallo = std::fs::create_dir_all(carpeta).err();
    registro::iniciar(carpeta);
    if let Some(error) = fallo {
        registro::anotar(format!("no se pudo crear la carpeta del historial: {error}"));
    }
}

fn ruta_del_historial(en_guion: bool) -> Option<(PathBuf, Option<CarpetaTemporal>)> {
    let configurada =
        std::env::var_os(ENV_DATOS).filter(|valor| !valor.is_empty()).map(PathBuf::from);
    if en_guion {
        if let Some(elegida) = configurada {
            if es_ruta_real(&elegida) {
                println!("guion: no se puede usar la carpeta del historial real");
                return None;
            }
            iniciar_carpeta(&elegida);
            return Some((elegida.join(ARCHIVO), None));
        }
        let Ok(temporal) =
            CarpetaTemporal::crear(format!("{CARPETA}-guion-{}", std::process::id()))
        else {
            println!("guion: no se pudo crear la carpeta temporal");
            return None;
        };
        registro::iniciar(temporal.ruta());
        return Some((temporal.archivo(ARCHIVO), Some(temporal)));
    }
    let carpeta = configurada.unwrap_or_else(carpeta_real);
    iniciar_carpeta(&carpeta);
    Some((carpeta.join(ARCHIVO), None))
}

fn adoptar_ventana(window: &Window) {
    let manija = HasWindowHandle::window_handle(window).map(|manija| manija.as_raw());
    if let Ok(RawWindowHandle::Win32(nativa)) = manija {
        ventana::adoptar(HWND(nativa.hwnd.get() as *mut _));
    }
}

fn opciones_del_panel() -> WindowOptions {
    let medida = size(px(ANCHO_DEL_PANEL), px(ALTO_DEL_PANEL));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), medida))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

fn abrir_panel(
    ruta: PathBuf,
    eventos: async_channel::Receiver<eventos::Evento>,
    guion_pendiente: Option<GuionPendiente>,
    cx: &mut App,
) {
    gpui_kit::init(cx);
    tema::instalar(cx);
    let en_guion = guion_pendiente.is_some();
    let entorno: Rc<dyn Entorno> = if en_guion {
        Rc::new(guion::EntornoGuion)
    } else {
        Rc::new(Windows)
    };
    let ruta_panel = ruta.clone();
    let abierto = gpui_kit::open_window(opciones_del_panel(), cx, |window, cx| {
        adoptar_ventana(window);
        if en_guion {
            guion::ocultar_de_la_barra(window);
        }
        tema::seguir_al_sistema(window, cx);
        cx.new(|cx| Panel::new(Inicio { ruta: ruta_panel, eventos, entorno }, window, cx))
    });
    match abierto {
        Ok((ventana_gpui, panel)) => {
            if let Some(GuionPendiente { archivo, temporal }) = guion_pendiente {
                cx.spawn(async move |cx| {
                    let parametros =
                        guion::Parametros { archivo, ruta_db: ruta, temporal, ventana_gpui, panel };
                    guion::correr(parametros, cx).await;
                })
                .detach();
            }
        }
        Err(error) => {
            registro::anotar(format!("no se pudo abrir el panel: {error}"));
            cx.quit();
        }
    }
}

fn argumento_guion() -> Option<PathBuf> {
    let mut argumentos = std::env::args_os().skip(1);
    while let Some(argumento) = argumentos.next() {
        if argumento == "--guion" {
            return argumentos.next().map(PathBuf::from);
        }
    }
    None
}

fn main() -> windows::core::Result<()> {
    let archivo_guion = argumento_guion();
    let Some((ruta, temporal)) = ruta_del_historial(archivo_guion.is_some()) else {
        return Ok(());
    };
    let guion_pendiente =
        archivo_guion.map(|archivo| GuionPendiente { archivo, temporal });
    let _instancia = if guion_pendiente.is_some() {
        ventana::trabajar_fuera_de_pantalla();
        None
    } else {
        let tomada = match instancia::InstanciaUnica::tomar() {
            Ok(Some(instancia)) => instancia,
            Ok(None) => return Ok(()),
            Err(error) => {
                registro::anotar(format!("no se pudo verificar la instancia única: {error}"));
                return Err(error);
            }
        };
        nucleo::lanzar(ruta.clone());
        if let Err(error) = teclado::instalar_ganchos() {
            registro::anotar(format!("no se pudieron instalar los ganchos: {error}"));
            return Err(error);
        }
        Some(tomada)
    };
    let eventos = eventos::receptor();
    gpui_kit::application()
        .with_assets(tema::Recursos)
        .run(move |cx| abrir_panel(ruta, eventos, guion_pendiente, cx));
    Ok(())
}
