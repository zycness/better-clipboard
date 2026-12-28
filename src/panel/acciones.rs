use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{App, Context, Image, ImageFormat, ImageSource, Pixels, Point, ScrollStrategy};

use super::{
    AccionDeVacio, DURACION_DEL_AVISO_DE_BORRADO, Deslizamiento, FalloEnPie, MiniaturaCargada,
    Panel, Pantalla, RELLENO_SOBRE_LA_LISTA, Raton, abrir_historial,
};
use crate::historial::{Ficha, Filtro};
use crate::registro;

impl Panel {
    pub(super) fn pantalla(&self) -> Pantalla {
        if self.historial.is_none() {
            Pantalla::Ilegible
        } else if !self.fichas.is_empty() {
            Pantalla::Lista
        } else if !self.busqueda.is_empty() {
            Pantalla::SinResultados
        } else {
            match self.filtro {
                Filtro::Todo => Pantalla::PrimeraVez,
                Filtro::Fijados => Pantalla::NadaFijado,
                _ => Pantalla::FiltroVacio,
            }
        }
    }

    pub(super) fn accion_de_vacio(&self) -> Option<AccionDeVacio> {
        match self.pantalla() {
            Pantalla::Ilegible => Some(AccionDeVacio::Reintentar),
            Pantalla::SinResultados if self.afuera > 0 => Some(AccionDeVacio::BuscarEnTodo),
            Pantalla::SinResultados => Some(AccionDeVacio::BorrarLaBusqueda),
            Pantalla::FiltroVacio => Some(AccionDeVacio::VerTodo),
            Pantalla::PrimeraVez | Pantalla::NadaFijado | Pantalla::Lista => None,
        }
    }

    pub(super) fn ejecutar_vacio(&mut self, accion: AccionDeVacio, cx: &mut Context<Self>) {
        match accion {
            AccionDeVacio::BuscarEnTodo | AccionDeVacio::VerTodo => {
                self.cambiar_filtro(Filtro::Todo, cx);
            }
            AccionDeVacio::BorrarLaBusqueda => self.vaciar_busqueda(cx),
            AccionDeVacio::Reintentar => self.reintentar(cx),
            AccionDeVacio::AbrirLaCarpeta => cx.reveal_path(&self.ruta),
        }
    }

    fn reintentar(&mut self, cx: &mut Context<Self>) {
        self.entorno.reintentar_historial();
        self.historial = abrir_historial(&self.ruta);
        self.recargar();
        self.al_principio();
        self.sincronizar_cierre(false);
        cx.notify();
    }

    fn leer(&self) -> Option<rusqlite::Result<(Vec<Ficha>, usize)>> {
        let historial = self.historial.as_ref()?;
        Some(historial.listar(self.filtro, &self.busqueda).and_then(|fichas| {
            let sin_resultados = fichas.is_empty() && !self.busqueda.is_empty();
            let afuera = if sin_resultados && self.filtro != Filtro::Todo {
                historial.contar(Filtro::Todo, &self.busqueda)?
            } else {
                0
            };
            Ok((fichas, afuera))
        }))
    }

    pub(super) fn recargar(&mut self) {
        match self.leer() {
            Some(Ok((fichas, afuera))) => {
                self.fichas = fichas;
                self.afuera = afuera;
            }
            Some(Err(error)) => {
                registro::anotar(format!("no se pudo leer el historial: {error}"));
                self.historial = None;
                self.fichas.clear();
                self.afuera = 0;
            }
            None => {
                self.fichas.clear();
                self.afuera = 0;
            }
        }
        self.medir_filas();
        if self.posicion_elegida().is_none() {
            self.elegida = self.fichas.first().map(|ficha| ficha.id);
        }
    }

    pub(super) fn posicion_de(&self, id: i64) -> Option<usize> {
        self.fichas.iter().position(|ficha| ficha.id == id)
    }

    pub(super) fn posicion_elegida(&self) -> Option<usize> {
        self.posicion_de(self.elegida?)
    }

    pub(super) fn ficha_elegida(&self) -> Option<&Ficha> {
        self.fichas.get(self.posicion_elegida()?)
    }

    pub(super) fn elegir_posicion(&mut self, posicion: usize) {
        if let Some(ficha) = self.fichas.get(posicion) {
            self.elegida = Some(ficha.id);
            self.desplazamiento.scroll_to_item(posicion, ScrollStrategy::Top);
        }
    }

    pub(super) fn al_principio(&mut self) {
        self.elegida = self.fichas.first().map(|ficha| ficha.id);
        self.desplazamiento.set_offset(Point::default());
    }

    pub(super) fn primera_entera(&self) -> usize {
        let corrido = -self.desplazamiento.offset().y;
        let mut arriba = RELLENO_SOBRE_LA_LISTA.to_pixels(self.letra_base);
        for (posicion, medida) in self.altos.iter().enumerate() {
            if arriba >= corrido {
                return posicion;
            }
            arriba += medida.height;
        }
        self.altos.len()
    }

    pub(super) fn cambiar_filtro(&mut self, filtro: Filtro, cx: &mut Context<Self>) {
        self.filtro = filtro;
        self.buscar(cx);
    }

    pub(super) fn vaciar_busqueda(&mut self, cx: &mut Context<Self>) {
        self.busqueda.clear();
        self.buscar(cx);
    }

    pub(super) fn buscar(&mut self, cx: &mut Context<Self>) {
        self.deslizamiento = None;
        self.recargar();
        self.al_principio();
        self.sincronizar_cierre(false);
        cx.notify();
    }

    pub(super) fn pegar(&mut self, id: i64, sin_formato: bool, cx: &mut Context<Self>) {
        self.fallo = None;
        self.sincronizar_cierre(false);
        self.entorno.pedir_pegado(id, sin_formato);
        cx.notify();
    }

    pub(super) fn reintentar_fallo(&mut self, fallo: FalloEnPie, cx: &mut Context<Self>) {
        match fallo {
            FalloEnPie::Pegar => self.pegar_elegida(false, cx),
            FalloEnPie::BorrarHistorial => self.borrar_historial(cx),
        }
    }

    pub(super) fn pegar_elegida(&mut self, sin_formato: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.elegida {
            self.pegar(id, sin_formato, cx);
        }
    }

    fn deslizar(&mut self, desde: usize, salto: Pixels, cx: &mut Context<Self>) {
        self.deslizamientos += 1;
        self.deslizamiento = (!cx.reduce_motion()).then(|| Deslizamiento {
            desde,
            salto,
            inicio: Instant::now(),
            serie: self.deslizamientos,
        });
    }

    fn avisar_borrado(&mut self, cx: &mut Context<Self>) {
        self.recien_borrado = Some(cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(DURACION_DEL_AVISO_DE_BORRADO).await;
            let _ = panel.update(cx, |panel, cx| {
                panel.recien_borrado = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn borrar_elegida(&mut self, cx: &mut Context<Self>) {
        let Some(posicion) = self.posicion_elegida() else {
            return;
        };
        let (id, alto) = (self.fichas[posicion].id, self.altos[posicion].height);
        let Some(historial) = &self.historial else {
            return;
        };
        if let Err(error) = historial.borrar(id) {
            registro::anotar(format!("no se pudo borrar el ítem: {error}"));
            return;
        }
        self.soltar_miniatura(id, cx);
        self.recargar();
        self.elegir_posicion(posicion.min(self.fichas.len().saturating_sub(1)));
        self.deslizar(posicion, alto, cx);
        self.avisar_borrado(cx);
        self.acomodar_ver(cx);
        cx.notify();
    }

    pub(super) fn deshacer(&mut self, cx: &mut Context<Self>) {
        let Some(historial) = &self.historial else {
            return;
        };
        let revivido = match historial.deshacer_borrado() {
            Ok(Some(id)) => id,
            Ok(None) => return,
            Err(error) => {
                registro::anotar(format!("no se pudo deshacer el borrado: {error}"));
                return;
            }
        };
        self.recien_borrado = None;
        self.recargar();
        if let Some(posicion) = self.posicion_de(revivido) {
            self.elegir_posicion(posicion);
            self.deslizar(posicion + 1, -self.altos[posicion].height, cx);
        }
        self.acomodar_ver(cx);
        cx.notify();
    }

    pub(super) fn alternar_fijado(&mut self, cx: &mut Context<Self>) {
        let Some(posicion) = self.posicion_elegida() else {
            return;
        };
        let (id, fijado) = (self.fichas[posicion].id, self.fichas[posicion].fijado);
        let Some(historial) = &self.historial else {
            return;
        };
        if let Err(error) = historial.fijar(id, !fijado) {
            registro::anotar(format!("no se pudo cambiar el fijado: {error}"));
            return;
        }
        self.recargar();
        match self.posicion_de(id) {
            Some(nueva) => self.elegir_posicion(nueva),
            None => self.elegir_posicion(posicion.min(self.fichas.len().saturating_sub(1))),
        }
        self.acomodar_ver(cx);
        cx.notify();
    }

    pub(super) fn borrar_historial(&mut self, cx: &mut Context<Self>) {
        let Some(historial) = &self.historial else {
            return;
        };
        if let Err(error) = historial.borrar_historial() {
            registro::anotar(format!("no se pudo borrar el historial: {error}"));
            self.fallo = Some(FalloEnPie::BorrarHistorial);
            self.sincronizar_cierre(false);
            cx.notify();
            return;
        }
        self.fallo = None;
        self.aviso_de_copia = None;
        self.recien_borrado = None;
        self.deslizamiento = None;
        self.cerrar_ver(cx);
        self.soltar_miniaturas(cx);
        self.recargar();
        self.al_principio();
        self.sincronizar_cierre(false);
        cx.notify();
    }

    pub(super) fn miniatura(&mut self, id: i64) -> Option<Arc<Image>> {
        if let Some(guardada) = self.miniaturas.get(&id) {
            return guardada.as_ref().map(|miniatura| miniatura.imagen.clone());
        }
        let leida = self
            .historial
            .as_ref()
            .and_then(|historial| historial.miniatura(id).ok().flatten())
            .map(|miniatura| MiniaturaCargada {
                imagen: Arc::new(Image::from_bytes(ImageFormat::Png, miniatura.png)),
                ancho: miniatura.ancho,
                alto: miniatura.alto,
            });
        let imagen = leida.as_ref().map(|miniatura| miniatura.imagen.clone());
        self.miniaturas.insert(id, leida);
        imagen
    }

    fn soltar_miniatura(&mut self, id: i64, cx: &mut App) {
        if let Some(Some(miniatura)) = self.miniaturas.remove(&id) {
            ImageSource::Image(miniatura.imagen).remove_asset(cx);
        }
    }

    pub(super) fn soltar_miniaturas(&mut self, cx: &mut App) {
        for (_, miniatura) in self.miniaturas.drain() {
            if let Some(miniatura) = miniatura {
                ImageSource::Image(miniatura.imagen).remove_asset(cx);
            }
        }
    }

    pub(super) fn raton_movido(&self) -> bool {
        matches!(self.raton, Raton::Movido)
    }

    pub(super) fn mover_raton(&mut self, posicion: Point<Pixels>, cx: &mut Context<Self>) {
        match self.raton {
            Raton::Movido => {}
            Raton::Quieto(None) => self.raton = Raton::Quieto(Some(posicion)),
            Raton::Quieto(Some(inicial)) if inicial != posicion => {
                self.raton = Raton::Movido;
                cx.notify();
            }
            Raton::Quieto(Some(_)) => {}
        }
    }

    pub(super) fn raton_sobre(&mut self, id: i64, posicion: Point<Pixels>, cx: &mut Context<Self>) {
        self.mover_raton(posicion, cx);
        if self.raton_movido() && self.bajo_el_mouse != Some(id) {
            self.bajo_el_mouse = Some(id);
            cx.notify();
        }
    }

    pub(super) fn raton_fuera_de(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.bajo_el_mouse == Some(id) {
            self.bajo_el_mouse = None;
            cx.notify();
        }
    }
}
