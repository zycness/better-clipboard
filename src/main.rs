mod constantes;
mod cursor_de_texto;
mod eventos;
mod guion;
mod historial;
mod miniaturas;
mod nucleo;
mod origen;
mod panel;
mod portapapeles;
mod resumen;
mod teclado;
mod tema;
mod textos;
mod ventana;

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{
    App, AppContext as _, Bounds, Window, WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;

use constantes::{ALTO_DEL_PANEL, ANCHO_DEL_PANEL};
use panel::{Entorno, Inicio, Panel, Windows};

const CARPETA: &str = "better-clipboard";
const ARCHIVO: &str = "historial.db";
const ENV_DATOS: &str = "BETTER_CLIPBOARD_DATOS";

fn ruta_del_historial() -> PathBuf {
    let carpeta = std::env::var_os(ENV_DATOS).map(PathBuf::from).unwrap_or_else(|| {
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        base.join(CARPETA)
    });
    if let Err(error) = std::fs::create_dir_all(&carpeta) {
        println!("no se pudo crear la carpeta del historial: {error}");
    }
    carpeta.join(ARCHIVO)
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
    archivo_guion: Option<PathBuf>,
    cx: &mut App,
) {
    gpui_kit::init(cx);
    tema::instalar(cx);
    let en_guion = archivo_guion.is_some();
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
            if let Some(archivo) = archivo_guion {
                cx.spawn(async move |cx| {
                    let parametros = guion::Parametros { archivo, ruta_db: ruta, ventana_gpui, panel };
                    guion::correr(parametros, cx).await;
                })
                .detach();
            }
        }
        Err(error) => {
            println!("no se pudo abrir el panel: {error}");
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
    let ruta = ruta_del_historial();
    let eventos = eventos::receptor();
    if archivo_guion.is_some() {
        ventana::trabajar_fuera_de_pantalla();
    } else {
        nucleo::lanzar(ruta.clone());
        teclado::instalar_ganchos()?;
        println!("escuchando el portapapeles; Win+V abre el panel");
    }
    gpui_kit::application()
        .with_assets(tema::Recursos)
        .run(move |cx| abrir_panel(ruta, eventos, archivo_guion, cx));
    Ok(())
}
