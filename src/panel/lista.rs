use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex, v_virtual_list,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement as _, Rems, SharedString,
    Styled as _, Window, div, rems,
};

use super::menus::{Duenio, ancla_de_menu};
use super::{AccionDeVacio, Panel, Pantalla, RELLENO_SOBRE_LA_LISTA};
use crate::historial::Filtro;
use crate::textos;

const FILTROS: [Filtro; 5] =
    [Filtro::Todo, Filtro::Fijados, Filtro::Texto, Filtro::Imagenes, Filtro::Archivos];
const RENGLON_PRINCIPAL: Rems = rems(1.25);
const RENGLON_SECUNDARIO: Rems = rems(1.);

struct Vacio {
    titulo: SharedString,
    ayuda: Option<SharedString>,
    botones: Vec<(&'static str, AccionDeVacio)>,
}

pub(super) fn renglon_principal() -> Div {
    div().w_full().truncate().text_sm().line_height(RENGLON_PRINCIPAL)
}

pub(super) fn renglon_secundario(cx: &App) -> Div {
    h_flex()
        .w_full()
        .text_xs()
        .line_height(RENGLON_SECUNDARIO)
        .text_color(cx.theme().muted_foreground)
}

impl Panel {
    pub(super) fn girar_filtro(&mut self, atras: bool, cx: &mut Context<Self>) {
        let actual = FILTROS.iter().position(|filtro| *filtro == self.filtro).unwrap_or(0);
        let paso = if atras { FILTROS.len() - 1 } else { 1 };
        self.cambiar_filtro(FILTROS[(actual + paso) % FILTROS.len()], cx);
    }

    pub(super) fn boton_del_menu_del_historial(&self, cx: &mut Context<Self>) -> Div {
        let menu = self.menu_de(Duenio::Historial);
        div()
            .relative()
            .flex_shrink_0()
            .size_6()
            .child(
                Button::new("menu-del-historial")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Ellipsis))
                    .selected(menu.is_some())
                    .accessibility_label(textos::MENU_DEL_HISTORIAL)
                    .on_click(cx.listener(|panel, _, window, cx| {
                        panel.abrir_menu_del_historial(window, cx);
                    })),
            )
            .when_some(menu, |boton, menu| boton.child(ancla_de_menu(menu, self.letra_base)))
    }

    fn render_titulo(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .h_10()
            .flex_shrink_0()
            .px_4()
            .justify_between()
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(textos::TITULO))
            .child(self.boton_del_menu_del_historial(cx))
    }

    fn render_busqueda(&self, cx: &mut Context<Self>) -> Div {
        let tema = cx.theme();
        let texto = if self.busqueda.is_empty() {
            div().truncate().text_color(tema.muted_foreground).child(textos::BUSCAR)
        } else {
            h_flex()
                .overflow_hidden()
                .child(div().flex_shrink_0().whitespace_nowrap().child(self.busqueda.clone()))
                .child(div().flex_shrink_0().w_px().h_4().bg(tema.caret))
        };
        h_flex()
            .h_10()
            .flex_shrink_0()
            .px_4()
            .gap_2()
            .child(Icon::new(IconName::Search).size_4().text_color(tema.muted_foreground))
            .child(texto.flex_1().min_w_0().text_sm())
            .when(!self.busqueda.is_empty(), |fila| {
                fila.child(
                    Button::new("vaciar-la-busqueda")
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::Close))
                        .accessibility_label(textos::VACIAR_LA_BUSQUEDA)
                        .on_click(cx.listener(|panel, _, _, cx| panel.vaciar_busqueda(cx))),
                )
            })
            .child(self.boton_del_menu_del_historial(cx))
    }

    fn render_filtros(&self, cx: &mut Context<Self>) -> Div {
        let tema = cx.theme();
        let botones = FILTROS.into_iter().enumerate().map(|(posicion, filtro)| {
            let elegido = filtro == self.filtro;
            let nombre = textos::nombre_del_filtro(filtro);
            Button::new(("filtro", posicion))
                .ghost()
                .small()
                .selected(elegido)
                .accessibility_label(nombre)
                .child(
                    div()
                        .text_xs()
                        .when(!elegido, |texto| texto.text_color(tema.muted_foreground))
                        .child(nombre),
                )
                .on_click(cx.listener(move |panel, _, _, cx| panel.cambiar_filtro(filtro, cx)))
        });
        h_flex()
            .flex_shrink_0()
            .px_2()
            .pb_2()
            .gap_1()
            .border_b_1()
            .border_color(tema.border)
            .children(botones)
    }

    fn render_aviso_de_copia(&self, cx: &App) -> Option<Div> {
        let motivo = self.aviso_de_copia.as_ref()?;
        let tema = cx.theme();
        Some(
            h_flex()
                .flex_shrink_0()
                .items_start()
                .px_4()
                .py_1p5()
                .gap_2()
                .bg(tema.muted)
                .child(Icon::new(IconName::Info).size_4().flex_shrink_0())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .line_height(RENGLON_SECUNDARIO)
                        .child(textos::aviso_de_copia(motivo)),
                ),
        )
    }

    fn vacio(&self, pantalla: Pantalla) -> Vacio {
        let (titulo, ayuda, botones): (SharedString, Option<SharedString>, Vec<_>) = match pantalla {
            Pantalla::Ilegible => (
                textos::ILEGIBLE.into(),
                Some(textos::ILEGIBLE_AYUDA.into()),
                vec![
                    (textos::REINTENTAR, AccionDeVacio::Reintentar),
                    (textos::ABRIR_LA_CARPETA, AccionDeVacio::AbrirLaCarpeta),
                ],
            ),
            Pantalla::PrimeraVez | Pantalla::Lista => {
                (textos::PRIMERA_VEZ.into(), Some(textos::PRIMERA_VEZ_AYUDA.into()), Vec::new())
            }
            Pantalla::NadaFijado => {
                (textos::NADA_FIJADO.into(), Some(textos::NADA_FIJADO_AYUDA.into()), Vec::new())
            }
            Pantalla::FiltroVacio => (
                textos::filtro_vacio(self.filtro).into(),
                None,
                vec![(textos::VER_TODO, AccionDeVacio::VerTodo)],
            ),
            Pantalla::SinResultados if self.afuera > 0 => (
                textos::sin_resultados(&self.busqueda, self.filtro).into(),
                Some(textos::resultados_afuera(self.afuera).into()),
                vec![(textos::BUSCAR_EN_TODO, AccionDeVacio::BuscarEnTodo)],
            ),
            Pantalla::SinResultados => (
                textos::sin_resultados(&self.busqueda, self.filtro).into(),
                Some(textos::DONDE_SE_BUSCA.into()),
                vec![(textos::BORRAR_LA_BUSQUEDA, AccionDeVacio::BorrarLaBusqueda)],
            ),
        };
        Vacio { titulo, ayuda, botones }
    }

    fn render_vacio(&self, pantalla: Pantalla, cx: &mut Context<Self>) -> Div {
        let Vacio { titulo, ayuda, botones } = self.vacio(pantalla);
        let tema = cx.theme();
        let botones: Vec<_> = botones
            .into_iter()
            .map(|(rotulo, accion)| {
                Button::new(rotulo).outline().small().label(rotulo).on_click(
                    cx.listener(move |panel, _, _, cx| panel.ejecutar_vacio(accion, cx)),
                )
            })
            .collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap_1()
            .px_8()
            .child(
                div()
                    .text_sm()
                    .line_height(RENGLON_PRINCIPAL)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(titulo),
            )
            .when_some(ayuda, |vacio, ayuda| {
                vacio.child(
                    div()
                        .text_xs()
                        .line_height(RENGLON_SECUNDARIO)
                        .text_color(tema.muted_foreground)
                        .text_center()
                        .child(ayuda),
                )
            })
            .when(!botones.is_empty(), |vacio| {
                vacio.child(h_flex().mt_2().gap_2().children(botones))
            })
    }

    fn render_lista(&self, cx: &mut Context<Self>) -> Div {
        let filas = |panel: &mut Self, rango: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
            let primera_entera = panel.primera_entera();
            rango
                .map(|posicion| panel.render_fila(posicion, primera_entera, cx))
                .collect::<Vec<_>>()
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                v_virtual_list(cx.entity(), "historial", self.altos.clone(), filas)
                    .track_scroll(&self.desplazamiento)
                    .pt(RELLENO_SOBRE_LA_LISTA)
                    .px_2(),
            )
            .vertical_scrollbar(&self.desplazamiento)
    }

    pub(super) fn render_historial(
        &self,
        pantalla: Pantalla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let con_busqueda = !matches!(pantalla, Pantalla::Ilegible | Pantalla::PrimeraVez);
        let cuerpo = match pantalla {
            Pantalla::Lista => self.render_lista(cx),
            _ => self.render_vacio(pantalla, cx),
        };
        v_flex()
            .size_full()
            .map(|historial| match con_busqueda {
                true => historial.child(self.render_busqueda(cx)).child(self.render_filtros(cx)),
                false => historial.child(self.render_titulo(cx)),
            })
            .when(pantalla != Pantalla::Ilegible, |historial| {
                historial.children(self.render_aviso_de_copia(cx))
            })
            .child(cuerpo)
            .children(self.render_pie(pantalla, cx))
            .into_any_element()
    }
}
