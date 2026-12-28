use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement as _, ParentElement as _, Styled as _,
    Window, div,
};

use super::{AccionDeVacio, FalloEnPie, Panel, Pantalla};
use crate::historial::Tipo;
use crate::textos;

fn verbo(texto: &'static str, cx: &App) -> Div {
    div().text_xs().text_color(cx.theme().muted_foreground).child(texto)
}

fn accion(
    tecla: &'static str,
    texto: &'static str,
    cx: &App,
    al_elegir: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    Button::new(texto)
        .ghost()
        .small()
        .accessibility_label(texto)
        .child(Kbd::label(tecla))
        .child(verbo(texto, cx))
        .on_click(al_elegir)
        .into_any_element()
}

fn indicacion(tecla: &'static str, texto: &'static str, cx: &App) -> AnyElement {
    h_flex()
        .h_6()
        .px_2()
        .gap_1()
        .child(Kbd::label(tecla))
        .child(verbo(texto, cx))
        .into_any_element()
}

fn separador() -> AnyElement {
    div().flex_1().into_any_element()
}

impl Panel {
    fn tiene_formato(&self) -> bool {
        self.ficha_elegida().is_some_and(|ficha| ficha.tipo == Tipo::TextoConFormato)
    }

    fn accion_de_pegar(&self, cx: &mut Context<Self>) -> AnyElement {
        accion(
            textos::TECLA_ENTER,
            textos::PIE_PEGAR,
            cx,
            cx.listener(|panel, _, _, cx| panel.pegar_elegida(false, cx)),
        )
    }

    fn accion_de_pegar_sin_formato(&self, cx: &mut Context<Self>) -> AnyElement {
        accion(
            textos::TECLA_SHIFT_ENTER,
            textos::PIE_SIN_FORMATO,
            cx,
            cx.listener(|panel, _, _, cx| panel.pegar_elegida(true, cx)),
        )
    }

    fn accion_de_deshacer(&self, tecla: &'static str, cx: &mut Context<Self>) -> AnyElement {
        accion(tecla, textos::PIE_DESHACER, cx, cx.listener(|panel, _, _, cx| panel.deshacer(cx)))
    }

    fn pie_de_fallo(&self, fallo: FalloEnPie, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tema = cx.theme();
        let texto = match fallo {
            FalloEnPie::Pegar => textos::NO_SE_PUDO_PEGAR,
            FalloEnPie::BorrarHistorial => textos::NO_SE_PUDO_BORRAR_HISTORIAL,
        };
        vec![
            h_flex()
                .flex_1()
                .min_w_0()
                .pl_2()
                .gap_1()
                .child(Icon::new(IconName::CircleAlert).size_3p5().flex_shrink_0().text_color(tema.danger))
                .child(div().flex_1().min_w_0().truncate().text_xs().child(texto))
                .into_any_element(),
            Button::new(textos::PIE_REINTENTAR)
                .ghost()
                .small()
                .compact()
                .px_1()
                .accessibility_label(textos::PIE_REINTENTAR)
                .child(Kbd::label(textos::TECLA_ENTER))
                .child(verbo(textos::PIE_REINTENTAR, cx))
                .on_click(cx.listener(move |panel, _, _, cx| panel.reintentar_fallo(fallo, cx)))
                .into_any_element(),
        ]
    }

    fn pie_de_borrado(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            div().pl_2().text_xs().child(textos::ITEM_BORRADO).into_any_element(),
            separador(),
            self.accion_de_deshacer(textos::TECLA_DESHACER, cx),
        ]
    }

    fn pie_con_ctrl(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let fijada = self.ficha_elegida().is_some_and(|ficha| ficha.fijado);
        let fijar = if fijada { textos::PIE_SOLTAR } else { textos::PIE_FIJAR };
        vec![
            indicacion(textos::TECLAS_DE_NUMERO, textos::PIE_PEGAR, cx),
            accion(
                textos::LETRA_DE_FIJAR,
                fijar,
                cx,
                cx.listener(|panel, _, _, cx| panel.alternar_fijado(cx)),
            ),
            self.accion_de_deshacer(textos::LETRA_DE_DESHACER, cx),
        ]
    }

    fn pie_de_lista(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut acciones = vec![self.accion_de_pegar(cx)];
        if self.tiene_formato() {
            acciones.push(self.accion_de_pegar_sin_formato(cx));
        }
        acciones.push(accion(
            textos::TECLA_DERECHA,
            textos::PIE_VER,
            cx,
            cx.listener(|panel, _, _, cx| panel.ver_elegida(cx)),
        ));
        acciones
    }

    fn pie_de_vacio(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(elegida) = self.accion_de_vacio() else {
            return Vec::new();
        };
        let texto = match elegida {
            AccionDeVacio::BuscarEnTodo => textos::PIE_BUSCAR_EN_TODO,
            AccionDeVacio::BorrarLaBusqueda => textos::PIE_BORRAR_LA_BUSQUEDA,
            AccionDeVacio::VerTodo => textos::PIE_VER_TODO,
            AccionDeVacio::Reintentar | AccionDeVacio::AbrirLaCarpeta => textos::PIE_REINTENTAR,
        };
        vec![accion(
            textos::TECLA_ENTER,
            texto,
            cx,
            cx.listener(move |panel, _, _, cx| panel.ejecutar_vacio(elegida, cx)),
        )]
    }

    fn pie_de_ver(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut acciones = vec![
            accion(
                textos::TECLA_IZQUIERDA,
                textos::PIE_VOLVER,
                cx,
                cx.listener(|panel, _, _, cx| panel.volver_de_ver(cx)),
            ),
            self.accion_de_pegar(cx),
        ];
        if self.tiene_formato() {
            acciones.push(self.accion_de_pegar_sin_formato(cx));
        }
        acciones
    }

    pub(super) fn render_pie(&self, pantalla: Pantalla, cx: &mut Context<Self>) -> Option<Div> {
        let acciones = if pantalla == Pantalla::Ilegible {
            self.pie_de_vacio(cx)
        } else if let Some(fallo) = self.fallo {
            self.pie_de_fallo(fallo, cx)
        } else if self.ctrl && self.ver.is_none() && pantalla == Pantalla::Lista {
            self.pie_con_ctrl(cx)
        } else if self.recien_borrado.is_some() {
            self.pie_de_borrado(cx)
        } else if self.ver.is_some() {
            self.pie_de_ver(cx)
        } else if pantalla == Pantalla::Lista {
            self.pie_de_lista(cx)
        } else {
            self.pie_de_vacio(cx)
        };
        if acciones.is_empty() {
            return None;
        }
        Some(
            h_flex()
                .h_8()
                .flex_shrink_0()
                .px_2()
                .gap_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .children(acciones),
        )
    }
}
