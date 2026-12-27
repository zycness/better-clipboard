mod constantes;
mod eventos;
mod historial;
mod nucleo;
mod panel;
mod portapapeles;
mod resumen;
mod teclado;
mod ventana;

use std::error::Error;
use std::path::PathBuf;

use gpui_kit::component::Theme;
use gpui_kit::{
    App, AppContext as _, Bounds, Window, WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;

use constantes::{ALTO_DEL_PANEL, ANCHO_DEL_PANEL};
use historial::Historial;
use panel::Panel;

const CARPETA: &str = "better-clipboard";
const ARCHIVO: &str = "historial.db";

fn ruta_del_historial() -> Result<PathBuf, Box<dyn Error>> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("falta la variable LOCALAPPDATA")?;
    let carpeta = PathBuf::from(base).join(CARPETA);
    std::fs::create_dir_all(&carpeta)?;
    Ok(carpeta.join(ARCHIVO))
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

fn abrir_panel(historial: Historial, eventos: async_channel::Receiver<eventos::Evento>, cx: &mut App) {
    gpui_kit::init(cx);
    Theme::sync_system_appearance(None, cx);
    let abierto = gpui_kit::open_window(opciones_del_panel(), cx, |window, cx| {
        adoptar_ventana(window);
        cx.new(|cx| Panel::new(historial, eventos, cx))
    });
    if let Err(error) = abierto {
        println!("no se pudo abrir el panel: {error}");
        cx.quit();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let ruta = ruta_del_historial()?;
    let eventos = eventos::receptor();
    nucleo::lanzar(ruta.clone())?;
    teclado::instalar_ganchos()?;
    let historial = Historial::abrir(&ruta)?;
    println!("escuchando el portapapeles; Win+V abre el panel; Ctrl+C cierra");
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| abrir_panel(historial, eventos, cx));
    Ok(())
}
