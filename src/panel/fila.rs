use gpui_kit::assets::IconName;
use gpui_kit::component::animation::{EffectTransition, cubic_bezier};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::list::ListItem;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, Half as _, HighlightStyle, InteractiveElement as _,
    IntoElement, MouseButton, MouseMoveEvent, ObjectFit, ParentElement as _, Pixels, Rems,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, StyledText, div,
    img, rems,
};

use super::lista::{renglon_principal, renglon_secundario};
use super::menus::{Duenio, ancla_de_menu};
use super::{DURACION_DEL_DESLIZAMIENTO, Deslizamiento, Panel};
use crate::historial::{self, Ficha, Tipo};
use crate::textos;

const ANCHO_DE_MINIATURA: Rems = rems(5.25);
const NUMEROS_A_LA_VISTA: usize = 9;
const CURVA_DEL_DESLIZAMIENTO: (f32, f32, f32, f32) = (0.23, 1., 0.32, 1.);

impl Panel {
    fn primer_renglon(&self, ficha: &Ficha, cx: &App) -> Div {
        let texto: SharedString = ficha.fragmento.as_ref().unwrap_or(&ficha.resumen).clone().into();
        if self.busqueda.is_empty() {
            return renglon_principal().child(texto);
        }
        let resalte = HighlightStyle {
            color: Some(cx.theme().list_highlight_foreground),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let resaltes = historial::coincidencias(&texto, &self.busqueda)
            .into_iter()
            .map(|rango| (rango, resalte));
        renglon_principal().child(StyledText::new(texto.clone()).with_highlights(resaltes))
    }

    fn segundo_renglon(&self, ficha: &Ficha, cx: &App) -> Div {
        let hora = ficha.usado_ms.map(|usado_ms| self.reloj.hora_relativa(usado_ms));
        let cola = match (hora, ficha.tipo) {
            (Some(hora), Tipo::TextoConFormato) => {
                format!("{hora}{}{}", textos::SEPARADOR, textos::CON_FORMATO)
            }
            (Some(hora), _) => hora,
            (None, tipo) => textos::nombre_del_tipo(tipo).into(),
        };
        let cola = match &ficha.app {
            Some(_) => format!("{}{cola}", textos::SEPARADOR),
            None => cola,
        };
        renglon_secundario(cx)
            .when(ficha.fijado, |renglon| {
                renglon.child(
                    Icon::new(IconName::Pin)
                        .size_3()
                        .flex_shrink_0()
                        .mr_1()
                        .text_color(cx.theme().foreground),
                )
            })
            .when_some(ficha.app.clone(), |renglon, app| {
                renglon.child(div().min_w_0().truncate().child(app))
            })
            .child(div().flex_shrink_0().whitespace_nowrap().child(cola))
    }

    fn render_miniatura(&mut self, id: i64, cx: &App) -> AnyElement {
        let radio = cx.theme().radius.half();
        match self.miniatura(id) {
            Some(imagen) => div()
                .flex_shrink_0()
                .w(ANCHO_DE_MINIATURA)
                .h_12()
                .overflow_hidden()
                .rounded(radio)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .child(img(imagen).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            None => Skeleton::new()
                .flex_shrink_0()
                .w(ANCHO_DE_MINIATURA)
                .h_12()
                .rounded(radio)
                .into_any_element(),
        }
    }

    fn render_carril(
        &self,
        id: i64,
        numero: Option<usize>,
        con_boton: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let menu = self.menu_de(Duenio::Fila(id));
        div()
            .relative()
            .flex()
            .flex_shrink_0()
            .size_6()
            .items_center()
            .justify_center()
            .when_some(numero, |carril, numero| carril.child(Kbd::label(numero.to_string())))
            .when(numero.is_none() && (con_boton || menu.is_some()), |carril| {
                carril.child(
                    Button::new(("menu-de-la-fila", id as u64))
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::Ellipsis))
                        .selected(menu.is_some())
                        .accessibility_label(textos::MENU_DE_LA_FILA)
                        .on_click(cx.listener(move |panel, _, window, cx| {
                            cx.stop_propagation();
                            panel.abrir_menu_de_fila(id, window, cx);
                        })),
                )
            })
            .when_some(menu, |carril, menu| carril.child(ancla_de_menu(menu, self.letra_base)))
    }

    fn encabezado_de_fila(&mut self, id: i64, tipo: Tipo, cx: &App) -> Div {
        match tipo {
            Tipo::Imagen => h_flex().gap_3().child(self.render_miniatura(id, cx)),
            Tipo::Archivo | Tipo::Archivos => {
                let icono = if tipo == Tipo::Archivo { IconName::File } else { IconName::Files };
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(Icon::new(icono).size_4().flex_shrink_0().mt_0p5())
            }
            Tipo::Texto | Tipo::TextoConFormato => h_flex(),
        }
    }

    fn numero_de_fila(&self, posicion: usize, primera_entera: usize) -> Option<usize> {
        let orden = posicion.checked_sub(primera_entera)?;
        (self.ctrl && orden < NUMEROS_A_LA_VISTA).then_some(orden + 1)
    }

    fn envolver_deslizamiento(
        &self,
        posicion: usize,
        id: i64,
        alto: Pixels,
        fila: ListItem,
    ) -> AnyElement {
        let Some((salto, serie)) = self.deslizamiento_de(posicion) else {
            return fila.into_any_element();
        };
        let (x1, y1, x2, y2) = CURVA_DEL_DESLIZAMIENTO;
        let movil = EffectTransition::new(DURACION_DEL_DESLIZAMIENTO)
            .ease(cubic_bezier(x1, y1, x2, y2))
            .slide_y(salto, Pixels::ZERO)
            .apply(div().w_full().child(fila), ("deslizamiento", serie));
        div().id(("fila-movil", id as u64)).w_full().h(alto).child(movil).into_any_element()
    }

    pub(super) fn render_fila(
        &mut self,
        posicion: usize,
        primera_entera: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(ficha) = self.fichas.get(posicion) else {
            return div().into_any_element();
        };
        let (id, tipo) = (ficha.id, ficha.tipo);
        let elegida = self.elegida == Some(id);
        let con_boton = elegida || (self.raton_movido() && self.bajo_el_mouse == Some(id));
        let numero = self.numero_de_fila(posicion, primera_entera);
        let renglones = v_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(self.primer_renglon(ficha, cx))
            .child(self.segundo_renglon(ficha, cx));
        let carril = self.render_carril(id, numero, con_boton, cx);
        let alto = self.altos.get(posicion).map_or(Pixels::ZERO, |medida| medida.height);
        let contenido = self.encabezado_de_fila(id, tipo, cx);
        let (radio, borde) = (cx.theme().radius, cx.theme().list_active_border);
        let fila = ListItem::new(("fila", id as u64))
            .w_full()
            .h(alto)
            .px_2()
            .py_1()
            .rounded(radio)
            .selected(elegida)
            .confirmed(!self.raton_movido())
            .on_click(cx.listener(move |panel, _, _, cx| panel.pegar(id, false, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |panel, _, window, cx| panel.abrir_menu_de_fila(id, window, cx)),
            )
            .on_mouse_enter(cx.listener(move |panel, evento: &MouseMoveEvent, _, cx| {
                panel.raton_sobre(id, evento.position, cx);
            }))
            .on_hover(cx.listener(move |panel, encima: &bool, _, cx| {
                if !encima {
                    panel.raton_fuera_de(id, cx);
                }
            }))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(contenido.flex_1().min_w_0().child(renglones))
                    .child(carril),
            )
            .when(elegida, |fila| {
                fila.suffix(move |_, _| {
                    div().absolute().inset_0().rounded(radio).border_1().border_color(borde)
                })
            });
        self.envolver_deslizamiento(posicion, id, alto, fila)
    }

    fn deslizamiento_de(&self, posicion: usize) -> Option<(Pixels, usize)> {
        let Deslizamiento { desde, salto, inicio, serie } = self.deslizamiento.as_ref()?;
        (posicion >= *desde && inicio.elapsed() < DURACION_DEL_DESLIZAMIENTO)
            .then_some((*salto, *serie))
    }
}
