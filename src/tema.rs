use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::component::{Theme, ThemeRegistry};
use gpui_kit::{App, AssetSource, Result, SharedString, Window};

use crate::registro;

const TEMA: &str = include_str!("../design/tema.json");
const TEMA_OSCURO: &str = "better-clipboard oscuro";
const TEMA_CLARO: &str = "better-clipboard claro";

icon_assets!(IconosPropios, [Pin, Files]);

pub struct Recursos;

impl AssetSource for Recursos {
    fn load(&self, ruta: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match IconosPropios.load(ruta)? {
            Some(icono) => Ok(Some(icono)),
            None => Assets.load(ruta),
        }
    }

    fn list(&self, ruta: &str) -> Result<Vec<SharedString>> {
        let mut rutas = Assets.list(ruta)?;
        rutas.extend(IconosPropios.list(ruta)?);
        Ok(rutas)
    }
}

pub fn instalar(cx: &mut App) {
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(TEMA) {
        registro::anotar(format!("no se pudo cargar el tema: {error}"));
    }
    let temas = ThemeRegistry::global(cx).themes();
    let (oscuro, claro) = (temas.get(TEMA_OSCURO).cloned(), temas.get(TEMA_CLARO).cloned());
    let tema = Theme::global_mut(cx);
    if let Some(oscuro) = oscuro {
        tema.dark_theme = oscuro;
    }
    if let Some(claro) = claro {
        tema.light_theme = claro;
    }
    Theme::sync_system_appearance(None, cx);
}

pub fn seguir_al_sistema(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    window
        .observe_window_appearance(|window, cx| Theme::sync_system_appearance(Some(window), cx))
        .detach();
}
