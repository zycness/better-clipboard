use std::sync::LazyLock;

use async_channel::{Receiver, Sender};

pub enum Evento {
    Alternar,
    Arriba,
    Abajo,
    Confirmar,
    Cerrar,
    HistorialCambio,
    Pegado,
    FalloAlPegar(String),
}

static CANAL: LazyLock<(Sender<Evento>, Receiver<Evento>)> =
    LazyLock::new(async_channel::unbounded);

pub fn receptor() -> Receiver<Evento> {
    CANAL.1.clone()
}

pub fn emitir(evento: Evento) {
    let _ = CANAL.0.try_send(evento);
}
