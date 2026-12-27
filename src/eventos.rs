use std::sync::LazyLock;

use async_channel::{Receiver, Sender};

pub enum Tecla {
    Enter { sin_formato: bool },
    Numero(u8),
    Arriba,
    Abajo,
    RePag,
    AvPag,
    Inicio,
    Fin,
    Tab { atras: bool },
    Derecha,
    Izquierda,
    Texto(String),
    Retroceso,
    VaciarBusqueda,
    Suprimir,
    Deshacer,
    Fijar,
    Menu,
    BorrarHistorial,
    Escape,
}

pub enum MotivoSinGuardar {
    MuyGrande,
    Excluida,
    Ilegible,
}

pub enum Evento {
    Alternar,
    Tecla(Tecla),
    Ctrl(bool),
    Cerrar,
    HistorialCambio,
    MiniaturaLista(i64),
    CopiaSinGuardar(MotivoSinGuardar),
    Pegado,
    FalloAlPegar,
}

static CANAL: LazyLock<(Sender<Evento>, Receiver<Evento>)> =
    LazyLock::new(async_channel::unbounded);

pub fn receptor() -> Receiver<Evento> {
    CANAL.1.clone()
}

pub fn emitir(evento: Evento) {
    let _ = CANAL.0.try_send(evento);
}
