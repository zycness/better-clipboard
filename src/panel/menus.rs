use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, Context, DismissEvent, Div, Edges, Entity, Focusable as _, ParentElement as _, Pixels,
    Rems, SharedString, Styled as _, Subscription, WeakEntity, Window, anchored, deferred, div,
    rems,
};

use super::{CAPA_DEL_MENU, Panel};
use crate::historial::Tipo;
use crate::{registro, textos};

const ANCHO_DEL_MENU: Rems = rems(13.5);
const ANCHO_DE_LA_PREGUNTA: Rems = rems(19.);
const MARGEN_DEL_MENU: Rems = rems(0.5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Duenio {
    Fila(i64),
    Historial,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aspecto {
    Normal,
    Peligroso,
    Deshabilitado,
}

struct Opcion {
    rotulo: &'static str,
    atajo: &'static str,
    aspecto: Aspecto,
}

impl Opcion {
    fn nueva(rotulo: &'static str, atajo: &'static str) -> Self {
        Self { rotulo, atajo, aspecto: Aspecto::Normal }
    }

    fn peligrosa(rotulo: &'static str, atajo: &'static str) -> Self {
        Self { rotulo, atajo, aspecto: Aspecto::Peligroso }
    }

    fn habilitada(mut self, habilitada: bool) -> Self {
        if !habilitada {
            self.aspecto = Aspecto::Deshabilitado;
        }
        self
    }
}

pub(super) struct MenuAbierto {
    duenio: Duenio,
    menu: Entity<PopupMenu>,
    _cierre: Subscription,
}

pub(super) fn ancla_de_menu(menu: Entity<PopupMenu>, letra_base: Pixels) -> Div {
    let margen = MARGEN_DEL_MENU.to_pixels(letra_base);
    div().absolute().top_full().right_0().child(
        deferred(
            anchored()
                .anchor(Anchor::TopRight)
                .child(menu)
                .snap_to_window_with_margin(Edges::all(margen)),
        )
        .with_priority(CAPA_DEL_MENU),
    )
}

fn item(
    opcion: Opcion,
    panel: &WeakEntity<Panel>,
    accion: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> PopupMenuItem {
    let panel = panel.clone();
    let Opcion { rotulo, atajo, aspecto } = opcion;
    PopupMenuItem::element(move |_, cx| {
        let tema = cx.theme();
        h_flex()
            .flex_1()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .when(aspecto == Aspecto::Deshabilitado, |texto| {
                        texto.text_color(tema.muted_foreground)
                    })
                    .when(aspecto == Aspecto::Peligroso, |texto| texto.text_color(tema.danger))
                    .child(rotulo),
            )
            .child(div().text_xs().text_color(tema.muted_foreground).child(atajo))
    })
    .accessibility_label(rotulo)
    .disabled(aspecto == Aspecto::Deshabilitado)
    .on_click(move |_, window, cx| {
        let _ = panel.update(cx, |panel, cx| accion(panel, window, cx));
    })
}

impl Panel {
    pub(super) fn menu_de(&self, duenio: Duenio) -> Option<Entity<PopupMenu>> {
        let abierto = self.menu.as_ref()?;
        (abierto.duenio == duenio).then(|| abierto.menu.clone())
    }

    pub(super) fn hay_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub(super) fn cerrar_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.foco.focus(window, cx);
            self.sincronizar_cierre(window.has_active_dialog(cx));
            cx.notify();
        }
    }

    fn abrir_menu(
        &mut self,
        duenio: Duenio,
        window: &mut Window,
        cx: &mut Context<Self>,
        armar: impl FnOnce(PopupMenu, &WeakEntity<Self>) -> PopupMenu,
    ) {
        let panel = cx.entity().downgrade();
        let ancho = ANCHO_DEL_MENU.to_pixels(window.rem_size());
        let menu = PopupMenu::build(window, cx, |menu, _, _| armar(menu.min_w(ancho), &panel));
        menu.focus_handle(cx).focus(window, cx);
        let cierre = cx.subscribe_in(&menu, window, |panel, _, _: &DismissEvent, window, cx| {
            panel.menu = None;
            let en_dialogo = window.has_active_dialog(cx);
            if !en_dialogo {
                panel.foco.focus(window, cx);
            }
            panel.sincronizar_cierre(en_dialogo);
            cx.notify();
        });
        self.menu = Some(MenuAbierto { duenio, menu, _cierre: cierre });
        self.sincronizar_cierre(window.has_active_dialog(cx));
        cx.notify();
    }

    pub(super) fn abrir_menu_de_fila(
        &mut self,
        id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(posicion) = self.posicion_de(id) else {
            return;
        };
        let ficha = &self.fichas[posicion];
        let (con_formato, fijado) = (ficha.tipo == Tipo::TextoConFormato, ficha.fijado);
        self.elegir_posicion(posicion);
        self.abrir_menu(Duenio::Fila(id), window, cx, |menu, panel| {
            menu.item(item(
                Opcion::nueva(textos::PEGAR, textos::TECLA_ENTER),
                panel,
                |panel, _, cx| panel.pegar_elegida(false, cx),
            ))
            .when(con_formato, |menu| {
                menu.item(item(
                    Opcion::nueva(textos::PEGAR_SIN_FORMATO, textos::TECLA_SHIFT_ENTER),
                    panel,
                    |panel, _, cx| panel.pegar_elegida(true, cx),
                ))
            })
            .item(item(
                Opcion::nueva(textos::VER, textos::TECLA_DERECHA),
                panel,
                |panel, _, cx| panel.ver_elegida(cx),
            ))
            .separator()
            .item(item(
                Opcion::nueva(if fijado { textos::SOLTAR } else { textos::FIJAR }, textos::TECLA_FIJAR),
                panel,
                |panel, _, cx| panel.alternar_fijado(cx),
            ))
            .item(item(
                Opcion::peligrosa(textos::BORRAR, textos::TECLA_SUPRIMIR),
                panel,
                |panel, _, cx| panel.borrar_elegida(cx),
            ))
        });
    }

    pub(super) fn abrir_menu_del_historial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hay_borrables = self
            .historial
            .as_ref()
            .and_then(|historial| historial.borrables().ok())
            .is_some_and(|borrables| borrables.items > 0);
        self.abrir_menu(Duenio::Historial, window, cx, |menu, panel| {
            menu.item(item(
                Opcion::nueva(textos::BORRAR_HISTORIAL, textos::TECLA_BORRAR_HISTORIAL)
                    .habilitada(hay_borrables),
                panel,
                |panel, window, cx| panel.preguntar_borrado(window, cx),
            ))
            .item(item(Opcion::nueva(textos::CERRAR_LA_APP, ""), panel, |panel, window, cx| {
                panel.ocultar(window, cx);
                cx.quit();
            }))
        });
    }

    pub(super) fn preguntar_borrado(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(historial) = &self.historial else {
            return;
        };
        let borrables = match historial.borrables() {
            Ok(borrables) if borrables.items > 0 => borrables,
            Ok(_) => return,
            Err(error) => {
                registro::anotar(format!("no se pudo contar el historial: {error}"));
                return;
            }
        };
        let titulo: SharedString = textos::pregunta_de_borrado(borrables.items).into();
        let consecuencia: SharedString =
            textos::consecuencia_del_borrado(borrables.fijados).into();
        let boton: SharedString = textos::boton_de_borrado(borrables.items).into();
        let ancho = ANCHO_DE_LA_PREGUNTA.to_pixels(window.rem_size());
        let panel = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |pregunta, _, _| {
            let panel = panel.clone();
            pregunta
                .confirm()
                .keyboard(false)
                .width(ancho)
                .centered()
                .title(titulo.clone())
                .description(consecuencia.clone())
                .ok_text(boton.clone())
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(textos::CANCELAR)
                .on_ok(move |_, _, cx| {
                    let _ = panel.update(cx, |panel, cx| panel.borrar_historial(cx));
                    true
                })
        });
        self.sincronizar_cierre(true);
    }
}
