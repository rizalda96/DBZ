//! The Server Monitor's own connections: a worker for each monitor tab, asked for the
//! process list while the tab is shown, and dropped with the tab (once a recording on it
//! has stopped). Not the connection's own worker, where a refresh would wait behind the
//! slow query it is meant to show. The recording itself is in `recording.rs`.

use std::sync::mpsc::{Receiver, Sender};
use std::time::{Instant, SystemTime};

use eframe::egui;

use super::{Dbz, Tab};
use crate::shared::fmt_local;
use crate::ui::views::MonitorTab;
use crate::worker::{self, Reply, ReplyTo, Req, Resp};

/// A monitor tab's own worker.
pub(super) struct MonitorLink {
    pub(super) tx: Sender<Req>,
    pub(super) rx: Receiver<Reply>,
}

impl Dbz {
    /// Tools › Server Monitor: the connection's monitor tab; a new one starts Live.
    pub(super) fn open_monitor(&mut self, cid: u64) {
        if let Some((id, true)) = self.monitor_tab(cid) {
            self.record_start(id);
        }
    }

    /// The connection's monitor tab, opened (and true) when there was none. Returns its id.
    pub(super) fn monitor_tab(&mut self, cid: u64) -> Option<(u64, bool)> {
        if let Some(i) = self.ws.tabs.iter().position(|t| matches!(t, Tab::Monitor(m) if m.cid == cid)) {
            self.focus_tab(i);
            return Some((self.ws.tabs[i].id(), false));
        }
        self.ws.conn(cid)?;
        let id = self.new_tab_id();
        self.push_tab(Tab::Monitor(MonitorTab::new(id, cid)));
        Some((id, true))
    }

    /// A worker of its own for `cid`.
    fn monitor_worker(&self, cid: u64) -> Option<MonitorLink> {
        let c = self.ws.conn(cid)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let reply = ReplyTo { tx, ctx: self.ctx().clone() };
        Some(MonitorLink { tx: worker::spawn(c.cfg.clone(), reply), rx })
    }

    /// Sends `req` on tab `id`'s worker, opening it first; false when it could not.
    pub(super) fn monitor_send(&mut self, id: u64, cid: u64, req: Req) -> bool {
        if !self.monitors.contains_key(&id) {
            let Some(link) = self.monitor_worker(cid) else { return false };
            self.monitors.insert(id, link);
        }
        let sent = self.monitors.get(&id).is_some_and(|link| link.tx.send(req).is_ok());
        if !sent {
            self.monitors.remove(&id);
        }
        sent
    }

    /// Each frame: lets go of the workers of closed tabs (unless a recording on them is
    /// still stopping), takes in their answers, and asks again for the shown monitor's
    /// list when it is due.
    pub(super) fn monitor_step(&mut self, ctx: &egui::Context) {
        let open: Vec<u64> = self.ws.tabs.iter().filter_map(|t| if let Tab::Monitor(m) = t { Some(m.id) } else { None }).collect();
        let recordings = &self.recordings;
        self.monitors.retain(|id, _| open.contains(id) || recordings.holds_tab(*id));
        self.monitor_poll();
        let shown = self.ws.active.checked_sub(1).and_then(|i| self.ws.tabs.get(i));
        let Some(Tab::Monitor(m)) = shown else { return };
        if m.page != 1 {
            return;
        }
        let now = Instant::now();
        let (id, cid, due) = (m.id, m.cid, m.due_in(now));
        match due {
            Some(wait) if wait.is_zero() => self.ask_processes(id, cid, now),
            Some(wait) => ctx.request_repaint_after(wait),
            None => {}
        }
    }

    fn monitor_poll(&mut self) {
        let mut answers = vec![];
        for (id, link) in &self.monitors {
            answers.extend(link.rx.try_iter().map(|(_, resp)| (*id, resp)));
        }
        for (id, resp) in answers {
            self.monitor_reply(id, resp);
        }
    }

    fn monitor_reply(&mut self, id: u64, resp: Resp) {
        let result = match resp {
            Resp::Processes(r) => r.map_err(|e| e.to_string()),
            Resp::ConnectFailed(e) => {
                // The worker has ended; the next request connects again.
                self.monitors.remove(&id);
                self.recording_lost(id, &e.to_string());
                Err(format!("Can't connect: {}", e))
            }
            Resp::RecordStarted(r) => return self.record_started(id, r),
            Resp::Recorded(r) => return self.recorded(id, r),
            Resp::RecordStopped(failed) => return self.record_stopped(id, failed),
            // A monitor worker is only sent the requests above.
            _ => return,
        };
        if let Some(Tab::Monitor(m)) = self.ws.tab_mut(id) {
            m.arrived(result, fmt_local(SystemTime::now()));
        }
    }

    /// Sends the process list request on the tab's own connection, opening it first.
    fn ask_processes(&mut self, id: u64, cid: u64, now: Instant) {
        let Some(Tab::Monitor(m)) = self.ws.tab_mut(id) else { return };
        let req = Req::Processes { hide_empty: m.hide_empty };
        let sent = self.monitor_send(id, cid, req);
        let Some(Tab::Monitor(m)) = self.ws.tab_mut(id) else { return };
        if sent {
            m.sent(now);
        } else {
            m.arrived(Err("The monitor's connection was closed; it opens again on the next refresh".into()), fmt_local(SystemTime::now()));
        }
    }
}
