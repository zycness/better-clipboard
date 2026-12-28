use gpui_kit::component::WindowExt as _;
use gpui_kit::{Context, Window};

use super::ver::Salto;
use super::{FalloEnPie, Panel, Pantalla, Paso, Reenvio};
use crate::eventos::Tecla;

const TECLA_DE_CONFIRMAR: &str = "enter";
const TECLA_DE_SUBIR: &str = "up";
const TECLA_DE_BAJAR: &str = "down";
const TECLA_DE_AVANZAR: &str = "tab";
const TECLA_DE_RETROCEDER: &str = "shift-tab";

enum Modo {
    Pregunta,
    Menu,
    Ver,
    Lista,
}

fn bajada(tecla: &'static str) -> Paso {
    Paso::Reenviar(Reenvio { tecla, con_subida: false })
}

fn pulsacion(tecla: &'static str) -> Paso {
    Paso::Reenviar(Reenvio { tecla, con_subida: true })
}

fn salto_en_ver(tecla: &Tecla) -> Option<Salto> {
    match tecla {
        Tecla::RePag => Some(Salto::PaginaArriba),
        Tecla::AvPag => Some(Salto::PaginaAbajo),
        Tecla::Inicio => Some(Salto::Principio),
        Tecla::Fin => Some(Salto::Final),
        _ => None,
    }
}

impl Panel {
    fn modo(&self, window: &mut Window, cx: &mut Context<Self>) -> Modo {
        if window.has_active_dialog(cx) {
            Modo::Pregunta
        } else if self.hay_menu() {
            Modo::Menu
        } else if self.ver.is_some() {
            Modo::Ver
        } else {
            Modo::Lista
        }
    }

    pub(super) fn tecla(
        &mut self,
        tecla: Tecla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Paso {
        match self.modo(window, cx) {
            Modo::Pregunta => return self.tecla_en_la_pregunta(tecla, window, cx),
            Modo::Menu => return self.tecla_en_un_menu(tecla, window, cx),
            Modo::Ver => self.tecla_en_ver(tecla, cx),
            Modo::Lista => self.tecla_en_la_lista(tecla, window, cx),
        }
        Paso::Nada
    }

    fn tecla_en_la_pregunta(
        &mut self,
        tecla: Tecla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Paso {
        match tecla {
            Tecla::Enter { .. } => pulsacion(TECLA_DE_CONFIRMAR),
            Tecla::Tab { atras: false } | Tecla::Derecha => bajada(TECLA_DE_AVANZAR),
            Tecla::Tab { atras: true } | Tecla::Izquierda => bajada(TECLA_DE_RETROCEDER),
            Tecla::Escape => {
                window.close_dialog(cx);
                self.foco.focus(window, cx);
                Paso::Nada
            }
            _ => Paso::Nada,
        }
    }

    fn tecla_en_un_menu(
        &mut self,
        tecla: Tecla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Paso {
        match tecla {
            Tecla::Enter { .. } => bajada(TECLA_DE_CONFIRMAR),
            Tecla::Arriba => bajada(TECLA_DE_SUBIR),
            Tecla::Abajo => bajada(TECLA_DE_BAJAR),
            Tecla::Menu | Tecla::Escape => {
                self.cerrar_menu(window, cx);
                Paso::Nada
            }
            _ => Paso::Nada,
        }
    }

    fn editar_en_ver(&mut self, tecla: Tecla, cx: &mut Context<Self>) {
        match tecla {
            Tecla::Suprimir => self.borrar_elegida(cx),
            Tecla::Deshacer => self.deshacer(cx),
            Tecla::Fijar => self.alternar_fijado(cx),
            _ => {}
        }
    }

    fn tecla_en_ver(&mut self, tecla: Tecla, cx: &mut Context<Self>) {
        self.atender_fallo(cx);
        if let Some(salto) = salto_en_ver(&tecla) {
            self.desplazar_ver(salto, cx);
            return;
        }
        match tecla {
            Tecla::Enter { sin_formato } => self.pegar_elegida(sin_formato, cx),
            Tecla::Arriba => self.ver_vecino(false, cx),
            Tecla::Abajo => self.ver_vecino(true, cx),
            Tecla::Izquierda | Tecla::Retroceso | Tecla::Escape => self.volver_de_ver(cx),
            otra => self.editar_en_ver(otra, cx),
        }
    }

    fn tecla_global_de_lista(
        &mut self,
        tecla: &Tecla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match tecla {
            Tecla::Escape => self.ocultar(window, cx),
            Tecla::Enter { sin_formato } => match self.accion_de_vacio() {
                Some(accion) => self.ejecutar_vacio(accion, cx),
                None => self.pegar_elegida(*sin_formato, cx),
            },
            Tecla::BorrarHistorial => self.preguntar_borrado(window, cx),
            Tecla::Deshacer => self.deshacer(cx),
            _ => return false,
        }
        true
    }

    fn tecla_de_busqueda(&mut self, tecla: &Tecla, cx: &mut Context<Self>) -> bool {
        match tecla {
            Tecla::Tab { atras } => self.girar_filtro(*atras, cx),
            Tecla::Texto(texto) => {
                self.busqueda.push_str(texto);
                self.buscar(cx);
            }
            Tecla::Retroceso => {
                if self.busqueda.pop().is_some() {
                    self.buscar(cx);
                }
            }
            Tecla::VaciarBusqueda => {
                if !self.busqueda.is_empty() {
                    self.vaciar_busqueda(cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn tecla_de_movimiento(&mut self, tecla: &Tecla, cx: &mut Context<Self>) -> bool {
        match tecla {
            Tecla::Arriba => self.mover(false, cx),
            Tecla::Abajo => self.mover(true, cx),
            Tecla::RePag => self.pasar_pagina(false, cx),
            Tecla::AvPag => self.pasar_pagina(true, cx),
            Tecla::Inicio => self.elegir(0, cx),
            Tecla::Fin => self.elegir(self.fichas.len().saturating_sub(1), cx),
            _ => return false,
        }
        true
    }

    fn tecla_de_item(&mut self, tecla: Tecla, window: &mut Window, cx: &mut Context<Self>) {
        match tecla {
            Tecla::Numero(numero) => self.pegar_numero(numero, cx),
            Tecla::Derecha => self.ver_elegida(cx),
            Tecla::Suprimir => self.borrar_elegida(cx),
            Tecla::Fijar => self.alternar_fijado(cx),
            Tecla::Menu => {
                if let Some(id) = self.elegida {
                    self.abrir_menu_de_fila(id, window, cx);
                }
            }
            _ => {}
        }
    }

    fn tecla_en_la_lista(&mut self, tecla: Tecla, window: &mut Window, cx: &mut Context<Self>) {
        let fallo = self.atender_fallo(cx);
        if matches!(tecla, Tecla::Enter { sin_formato: false })
            && fallo == Some(FalloEnPie::BorrarHistorial)
        {
            self.borrar_historial(cx);
            return;
        }
        if self.tecla_global_de_lista(&tecla, window, cx) {
            return;
        }
        if matches!(self.pantalla(), Pantalla::Ilegible | Pantalla::PrimeraVez) {
            return;
        }
        if self.tecla_de_busqueda(&tecla, cx) || self.tecla_de_movimiento(&tecla, cx) {
            return;
        }
        self.tecla_de_item(tecla, window, cx);
    }

    fn atender_fallo(&mut self, cx: &mut Context<Self>) -> Option<FalloEnPie> {
        let fallo = self.fallo.take();
        if fallo.is_some() {
            cx.notify();
        }
        fallo
    }

    fn elegir(&mut self, posicion: usize, cx: &mut Context<Self>) {
        self.elegir_posicion(posicion);
        cx.notify();
    }

    fn mover(&mut self, adelante: bool, cx: &mut Context<Self>) {
        let Some(posicion) = self.posicion_elegida() else {
            return;
        };
        let vecina = if adelante { posicion + 1 } else { posicion.saturating_sub(1) };
        self.elegir(vecina, cx);
    }

    fn pasar_pagina(&mut self, adelante: bool, cx: &mut Context<Self>) {
        let Some(mut posicion) = self.posicion_elegida() else {
            return;
        };
        let mut resto = self.desplazamiento.bounds().size.height - self.altos[posicion].height;
        loop {
            let vecina = if adelante { posicion + 1 } else { posicion.wrapping_sub(1) };
            let Some(medida) = self.altos.get(vecina) else {
                break;
            };
            posicion = vecina;
            resto -= medida.height;
            if resto < medida.height {
                break;
            }
        }
        self.elegir(posicion, cx);
    }

    fn pegar_numero(&mut self, numero: u8, cx: &mut Context<Self>) {
        let orden = usize::from(numero).saturating_sub(1);
        if let Some(id) = self.fichas.get(self.primera_entera() + orden).map(|ficha| ficha.id) {
            self.pegar(id, false, cx);
        }
    }
}
