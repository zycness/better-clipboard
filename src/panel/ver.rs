use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Image, ImageFormat, ImageSource,
    InteractiveElement as _,
    IntoElement as _, ObjectFit, ParentElement as _, Pixels, Rems, ScrollHandle, SharedString,
    Size, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window, div, img,
    point, px, rems, size,
};

use super::lista::{renglon_principal, renglon_secundario};
use super::{Panel, Pantalla};
use crate::historial::{Codificacion, Historial, Tipo, Vista};
use crate::{registro, textos};

const ESPERA_DE_LA_SILUETA: Duration = Duration::from_millis(200);
const ANCHO_TOPE_DE_MINIATURA: u32 = 168;
const ALTO_TOPE_DE_MINIATURA: u32 = 96;
const ALTO_FUERA_DE_LA_VISTA: Rems = rems(4.5);
const RENGLON_DE_LECTURA: Rems = rems(1.25);

pub(super) enum Salto {
    PaginaArriba,
    PaginaAbajo,
    Principio,
    Final,
}

enum Contenido {
    Cargando,
    Texto { texto: SharedString, mostrados: usize, total: usize },
    Imagen { imagen: Arc<Image>, ancho: u32, alto: u32, bytes: usize },
    Archivos(Vec<PathBuf>),
    Ilegible,
}

pub(super) struct Ver {
    id: i64,
    contenido: Contenido,
    desplazamiento: ScrollHandle,
    con_silueta: bool,
    _lectura: Option<Task<()>>,
    _espera: Option<Task<()>>,
}

fn contenido(vista: Option<Vista>) -> Contenido {
    match vista {
        Some(Vista::Texto { texto, total }) => {
            Contenido::Texto { mostrados: texto.chars().count(), texto: texto.into(), total }
        }
        Some(Vista::Imagen { ancho, alto, codificacion, datos }) => {
            let formato = match codificacion {
                Codificacion::Png => ImageFormat::Png,
                Codificacion::Bmp => ImageFormat::Bmp,
            };
            let bytes = datos.len();
            Contenido::Imagen {
                imagen: Arc::new(Image::from_bytes(formato, datos)),
                ancho,
                alto,
                bytes,
            }
        }
        Some(Vista::Archivos(rutas)) => Contenido::Archivos(rutas),
        None => Contenido::Ilegible,
    }
}

fn texto_de(ruta: Option<&std::ffi::OsStr>) -> SharedString {
    ruta.map(|parte| parte.to_string_lossy().into_owned()).unwrap_or_default().into()
}

fn render_archivo(ruta: &Path, cx: &App) -> Div {
    let carpeta = ruta.parent().map(|carpeta| carpeta.as_os_str());
    h_flex()
        .w_full()
        .items_start()
        .gap_2()
        .child(Icon::new(IconName::File).size_4().flex_shrink_0().mt_0p5())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(renglon_principal().child(texto_de(ruta.file_name())))
                .child(renglon_secundario(cx).child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_middle()
                        .child(texto_de(carpeta)),
                )),
        )
}

impl Panel {
    pub(super) fn ver_elegida(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.elegida {
            self.abrir_ver(id, cx);
        }
    }

    fn abrir_ver(&mut self, id: i64, cx: &mut Context<Self>) {
        self.cerrar_ver(cx);
        let Some(tipo) = self.posicion_de(id).map(|posicion| self.fichas[posicion].tipo) else {
            return;
        };
        let mut ver = Ver {
            id,
            contenido: Contenido::Cargando,
            desplazamiento: ScrollHandle::new(),
            con_silueta: false,
            _lectura: None,
            _espera: None,
        };
        if tipo == Tipo::Imagen {
            let ruta = self.ruta.clone();
            let lectura = cx.background_spawn(async move {
                Historial::abrir(&ruta).and_then(|historial| historial.vista(id))
            });
            ver._lectura = Some(cx.spawn(async move |panel, cx| {
                let vista = lectura.await.ok().flatten();
                let _ = panel.update(cx, |panel, cx| panel.recibir_vista(id, vista, cx));
            }));
            ver._espera = Some(cx.spawn(async move |panel, cx| {
                cx.background_executor().timer(ESPERA_DE_LA_SILUETA).await;
                let _ = panel.update(cx, |panel, cx| panel.mostrar_silueta(id, cx));
            }));
        } else {
            let vista = self.historial.as_ref().and_then(|historial| {
                historial
                    .vista(id)
                    .inspect_err(|error| {
                        registro::anotar(format!("no se pudo leer el ítem: {error}"));
                    })
                    .ok()
                    .flatten()
            });
            ver.contenido = contenido(vista);
        }
        self.ver = Some(ver);
        self.sincronizar_cierre(false);
        cx.notify();
    }

    fn recibir_vista(&mut self, id: i64, vista: Option<Vista>, cx: &mut Context<Self>) {
        if let Some(ver) = self.ver.as_mut().filter(|ver| ver.id == id) {
            ver.contenido = contenido(vista);
            cx.notify();
        }
    }

    fn mostrar_silueta(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(ver) = self.ver.as_mut().filter(|ver| ver.id == id) {
            ver.con_silueta = true;
            cx.notify();
        }
    }

    pub(super) fn cerrar_ver(&mut self, cx: &mut App) {
        if let Some(Ver { contenido: Contenido::Imagen { imagen, .. }, .. }) = self.ver.take() {
            ImageSource::Image(imagen).remove_asset(cx);
        }
    }

    pub(super) fn volver_de_ver(&mut self, cx: &mut Context<Self>) {
        self.cerrar_ver(cx);
        self.sincronizar_cierre(false);
        cx.notify();
    }

    pub(super) fn acomodar_ver(&mut self, cx: &mut Context<Self>) {
        let Some(visto) = self.ver.as_ref().map(|ver| ver.id) else {
            return;
        };
        match self.elegida {
            Some(id) if id == visto => {}
            Some(id) => self.abrir_ver(id, cx),
            None => self.cerrar_ver(cx),
        }
    }

    pub(super) fn ver_vecino(&mut self, adelante: bool, cx: &mut Context<Self>) {
        let Some(posicion) = self.posicion_elegida() else {
            return;
        };
        let vecina = if adelante { posicion + 1 } else { posicion.saturating_sub(1) };
        if vecina != posicion && vecina < self.fichas.len() {
            self.elegir_posicion(vecina);
            self.ver_elegida(cx);
        }
    }

    pub(super) fn desplazar_ver(&mut self, salto: Salto, cx: &mut Context<Self>) {
        let Some(ver) = &self.ver else {
            return;
        };
        let manija = &ver.desplazamiento;
        let (actual, fondo) = (manija.offset(), -manija.max_offset().y);
        let pagina = manija.bounds().size.height;
        let vertical = match salto {
            Salto::PaginaArriba => (actual.y + pagina).min(Pixels::ZERO),
            Salto::PaginaAbajo => (actual.y - pagina).max(fondo),
            Salto::Principio => Pixels::ZERO,
            Salto::Final => fondo,
        };
        manija.set_offset(point(actual.x, vertical));
        cx.notify();
    }

    fn medida_de_la_silueta(&self, id: i64, window: &Window) -> Option<Size<Pixels>> {
        let miniatura = self.miniaturas.get(&id)?.as_ref()?;
        let (ancho, alto) = (px(miniatura.ancho as f32), px(miniatura.alto as f32));
        if miniatura.ancho < ANCHO_TOPE_DE_MINIATURA && miniatura.alto < ALTO_TOPE_DE_MINIATURA {
            return Some(size(ancho, alto));
        }
        let disponible = window.viewport_size();
        let alto_disponible =
            disponible.height - ALTO_FUERA_DE_LA_VISTA.to_pixels(window.rem_size());
        let escala = (disponible.width / ancho).min(alto_disponible / alto);
        Some(size(ancho * escala, alto * escala))
    }

    fn origen_de_ver(&self, id: i64) -> Option<String> {
        let ficha = &self.fichas[self.posicion_de(id)?];
        let hora = match ficha.usado_ms {
            Some(usado_ms) => self.reloj.hora_relativa(usado_ms),
            None => textos::nombre_del_tipo(ficha.tipo).into(),
        };
        Some(match &ficha.app {
            Some(app) => format!("{app}{}{hora}", textos::SEPARADOR),
            None => hora,
        })
    }

    fn medida_de_ver(contenido: &Contenido) -> Option<String> {
        match contenido {
            Contenido::Texto { total, .. } => Some(textos::caracteres(*total)),
            Contenido::Imagen { ancho, alto, bytes, .. } => {
                Some(textos::medida_de_imagen(*ancho, *alto, *bytes))
            }
            Contenido::Archivos(rutas) => Some(textos::archivos(rutas.len())),
            Contenido::Cargando | Contenido::Ilegible => None,
        }
    }

    fn render_cabecera_de_ver(&self, ver: &Ver, cx: &mut Context<Self>) -> Div {
        let tema = cx.theme();
        let origen = self.origen_de_ver(ver.id);
        let medida = Self::medida_de_ver(&ver.contenido);
        h_flex()
            .h_10()
            .flex_shrink_0()
            .pl_3()
            .pr_4()
            .gap_1()
            .border_b_1()
            .border_color(tema.border)
            .child(
                Button::new("volver")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::ChevronLeft))
                    .accessibility_label(textos::VOLVER)
                    .on_click(cx.listener(|panel, _, _, cx| panel.volver_de_ver(cx))),
            )
            .child(div().flex_1().min_w_0().truncate().text_sm().children(origen))
            .when_some(medida, |cabecera, medida| {
                cabecera.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(tema.muted_foreground)
                        .child(medida),
                )
            })
    }

    fn render_lectura(&self, ver: &Ver, contenido: impl IntoIterator<Item = AnyElement>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .id("lectura")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&ver.desplazamiento)
                    .p_4()
                    .gap_2()
                    .children(contenido),
            )
            .vertical_scrollbar(&ver.desplazamiento)
    }

    fn render_imagen(&self, contenido: AnyElement, cx: &App) -> Div {
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .bg(cx.theme().muted)
            .child(contenido)
    }

    fn render_texto_de_ver(&self, ver: &Ver, cx: &App) -> Div {
        let Contenido::Texto { texto, mostrados, total } = &ver.contenido else {
            return div();
        };
        let lectura = div()
            .w_full()
            .text_sm()
            .line_height(RENGLON_DE_LECTURA)
            .child(texto.clone())
            .into_any_element();
        let aviso = (mostrados < total).then(|| {
            renglon_secundario(cx).child(textos::truncado(*mostrados, *total)).into_any_element()
        });
        self.render_lectura(ver, std::iter::once(lectura).chain(aviso))
    }

    fn render_silueta_de_ver(&self, id: i64, window: &Window, cx: &App) -> Div {
        let silueta = match self.medida_de_la_silueta(id, window) {
            Some(medida) => Skeleton::new().w(medida.width).h(medida.height),
            None => Skeleton::new().size_full(),
        };
        self.render_imagen(silueta.into_any_element(), cx)
    }

    fn render_cuerpo_de_ver(&self, ver: &Ver, window: &Window, cx: &App) -> Div {
        let tema = cx.theme();
        match &ver.contenido {
            Contenido::Texto { .. } => self.render_texto_de_ver(ver, cx),
            Contenido::Archivos(rutas) => self.render_lectura(
                ver,
                rutas.iter().map(|ruta| render_archivo(ruta, cx).into_any_element()),
            ),
            Contenido::Imagen { imagen, .. } => self.render_imagen(
                img(imagen.clone())
                    .size_full()
                    .object_fit(ObjectFit::ScaleDown)
                    .into_any_element(),
                cx,
            ),
            Contenido::Cargando if ver.con_silueta => self.render_silueta_de_ver(ver.id, window, cx),
            Contenido::Cargando => self.render_imagen(div().into_any_element(), cx),
            Contenido::Ilegible => v_flex().flex_1().min_h_0().items_center().justify_center().child(
                div().text_xs().text_color(tema.muted_foreground).child(textos::ITEM_ILEGIBLE),
            ),
        }
    }

    pub(super) fn render_ver(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(ver) = &self.ver else {
            return div().into_any_element();
        };
        v_flex()
            .size_full()
            .child(self.render_cabecera_de_ver(ver, cx))
            .child(self.render_cuerpo_de_ver(ver, window, cx))
            .children(self.render_pie(Pantalla::Lista, cx))
            .into_any_element()
    }
}
