//! Background workers. Each open connection gets its own thread that owns the driver
//! and answers requests one at a time, so the window never freezes.

mod ai_reads;
mod ai_thread;
mod handlers;
mod protocol;
mod recording;

pub use ai_thread::{ask_ai, list_ai_models, AiAsk, AiReply};
pub use protocol::{PageQuery, Purpose, Reply, Req, Resp, Started, TablePage};

/// One request answered on the caller's own driver, for tests that need the worker's
/// exact queries.
#[cfg(test)]
pub fn answer(d: &mut dyn crate::db::Driver, cfg: &ConnConfig, req: Req) -> Resp {
    handlers::handle(d, cfg, &mut handlers::State::default(), req)
}

use std::sync::mpsc::{Receiver, Sender};

use eframe::egui;

use crate::db::open_driver;
use crate::domain::ConnConfig;

/// Where a worker sends its replies, and how it wakes the UI.
#[derive(Clone)]
pub struct ReplyTo {
    pub tx: Sender<Reply>,
    pub ctx: egui::Context,
}

impl ReplyTo {
    fn send(&self, id: u64, resp: Resp) {
        // The UI owns the receiver; if it is gone the app is closing and nobody needs the reply.
        let _ = self.tx.send((id, resp));
        self.ctx.request_repaint();
    }
}

/// Starts a worker for `cfg` and returns the channel to send it requests.
pub fn spawn(cfg: ConnConfig, reply: ReplyTo) -> Sender<Req> {
    let (rtx, rrx) = std::sync::mpsc::channel::<Req>();
    std::thread::spawn(move || run(cfg, rrx, reply));
    rtx
}

/// Connects on the first request, then serves requests until the sender is dropped.
fn run(cfg: ConnConfig, rx: Receiver<Req>, reply: ReplyTo) {
    let Ok(first) = rx.recv() else { return };
    let mut driver = match open_driver(&cfg) {
        Ok(d) => d,
        Err(e) => return reply.send(cfg.id, Resp::ConnectFailed(e)),
    };
    let mut state = handlers::State::default();
    reply.send(cfg.id, handlers::handle(driver.as_mut(), &cfg, &mut state, first));
    while let Ok(req) = rx.recv() {
        reply.send(cfg.id, handlers::handle(driver.as_mut(), &cfg, &mut state, req));
    }
}
