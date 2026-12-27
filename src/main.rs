mod constantes;
mod cursor_de_texto;
mod eventos;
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
use panel::{Inicio, Panel, Windows};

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

fn abrir_panel(ruta: PathBuf, eventos: async_channel::Receiver<eventos::Evento>, cx: &mut App) {
    gpui_kit::init(cx);
    tema::instalar(cx);
    let abierto = gpui_kit::open_window(opciones_del_panel(), cx, |window, cx| {
        adoptar_ventana(window);
        tema::seguir_al_sistema(window, cx);
        cx.new(|cx| Panel::new(Inicio { ruta, eventos, entorno: Rc::new(Windows) }, window, cx))
    });
    if let Err(error) = abierto {
        println!("no se pudo abrir el panel: {error}");
        cx.quit();
    }
}

fn main() -> windows::core::Result<()> {
    let ruta = ruta_del_historial();
    let eventos = eventos::receptor();
    nucleo::lanzar(ruta.clone());
    teclado::instalar_ganchos()?;
    println!("escuchando el portapapeles; Win+V abre el panel");
    gpui_kit::application()
        .with_assets(tema::Recursos)
        .run(move |cx| abrir_panel(ruta, eventos, cx));
    Ok(())
}
