use async_channel::Receiver;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    UniformListScrollHandle, Window, div, uniform_list,
};

use crate::constantes::ITEMS_EN_EL_PANEL;
use crate::eventos::Evento;
use crate::historial::Historial;
use crate::{nucleo, ventana};

struct Fila {
    id: i64,
    resumen: SharedString,
}

pub struct Panel {
    historial: Historial,
    filas: Vec<Fila>,
    seleccionada: usize,
    falla: Option<SharedString>,
    desplazamiento: UniformListScrollHandle,
    _escucha: Task<()>,
}

impl Panel {
    pub fn new(historial: Historial, eventos: Receiver<Evento>, cx: &mut Context<Self>) -> Self {
        let escucha = cx.spawn(async move |panel, cx| {
            while let Ok(evento) = eventos.recv().await {
                if panel.update(cx, |panel, cx| panel.atender(evento, cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            historial,
            filas: Vec::new(),
            seleccionada: 0,
            falla: None,
            desplazamiento: UniformListScrollHandle::new(),
            _escucha: escucha,
        }
    }

    fn recargar(&mut self) {
        match self.historial.recientes(ITEMS_EN_EL_PANEL) {
            Ok(recientes) => {
                self.filas = recientes
                    .into_iter()
                    .map(|(id, resumen)| Fila { id, resumen: resumen.into() })
                    .collect();
                self.falla = None;
            }
            Err(error) => self.falla = Some(format!("No se pudo leer el historial: {error}").into()),
        }
        self.seleccionada = self.seleccionada.min(self.filas.len().saturating_sub(1));
    }

    fn seleccionar(&mut self, fila: usize) {
        self.seleccionada = fila;
        self.desplazamiento.scroll_to_item(fila, ScrollStrategy::Top);
    }

    fn abrir(&mut self) {
        self.recargar();
        self.seleccionar(0);
        ventana::mostrar();
    }

    fn confirmar(&mut self, fila: usize) {
        if let Some(fila) = self.filas.get(fila) {
            nucleo::pedir_pegado(fila.id);
        }
    }

    fn alternar(&mut self) {
        if ventana::visible() {
            ventana::ocultar();
        } else {
            self.abrir();
        }
    }

    fn refrescar(&mut self) {
        if ventana::visible() {
            self.recargar();
        }
    }

    fn atender(&mut self, evento: Evento, cx: &mut Context<Self>) {
        let ultima = self.filas.len().saturating_sub(1);
        match evento {
            Evento::Alternar => self.alternar(),
            Evento::Arriba => self.seleccionar(self.seleccionada.saturating_sub(1)),
            Evento::Abajo => self.seleccionar((self.seleccionada + 1).min(ultima)),
            Evento::Confirmar => self.confirmar(self.seleccionada),
            Evento::Cerrar | Evento::Pegado => ventana::ocultar(),
            Evento::HistorialCambio => self.refrescar(),
            Evento::FalloAlPegar(motivo) => self.falla = Some(motivo.into()),
        }
        cx.notify();
    }

    fn render_fila(&self, posicion: usize, cx: &mut Context<Self>) -> AnyElement {
        let fila = &self.filas[posicion];
        let tema = cx.theme();
        let fondo_al_pasar = tema.list_hover;
        let mut elemento = div()
            .id(("fila", fila.id as u64))
            .flex()
            .items_center()
            .w_full()
            .h_8()
            .px_2()
            .rounded(tema.radius)
            .text_sm()
            .hover(move |estilo| estilo.bg(fondo_al_pasar));
        if posicion == self.seleccionada {
            elemento = elemento.bg(tema.list_active);
        }
        let elemento = elemento
            .overflow_hidden()
            .child(div().flex_1().min_w_0().truncate().child(fila.resumen.clone()))
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.confirmar(posicion);
                cx.notify();
            }));
        div().w_full().px_1().overflow_hidden().child(elemento).into_any_element()
    }

    fn render_aviso(&self, texto: SharedString, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .px_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(texto)
            .into_any_element()
    }

    fn render_contenido(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(falla) = &self.falla {
            return self.render_aviso(falla.clone(), cx);
        }
        if self.filas.is_empty() {
            return self.render_aviso("Todavía no copiaste nada".into(), cx);
        }
        let filas = cx.processor(|panel: &mut Self, rango: std::ops::Range<usize>, _, cx| {
            rango.map(|posicion| panel.render_fila(posicion, cx)).collect::<Vec<_>>()
        });
        uniform_list("historial", self.filas.len(), filas)
            .track_scroll(&self.desplazamiento)
            .flex_1()
            .into_any_element()
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tema = cx.theme();
        div()
            .flex()
            .flex_col()
            .size_full()
            .pb_1()
            .bg(tema.background)
            .text_color(tema.foreground)
            .border_1()
            .border_color(tema.border)
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Portapapeles"),
            )
            .child(self.render_contenido(cx))
    }
}
