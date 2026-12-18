//! The Server Monitor's recording: Start and Stop on the monitor tab's own worker, and a
//! read every second while it records (shown or not). Live, which a monitor tab starts
//! with, changes nothing on the server. Record everything turns the server's logging on;
//! the steps that put it back are kept on disk until Stop has run them. Stop also runs
//! when the tab or its connection closes and when DBZ exits; a full recording a crash
//! left on is offered when the connection opens again.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;
use serde::{Deserialize, Serialize};

use super::monitor::MonitorLink;
use super::{Confirm, Dbz, Tab};
use crate::db::DbError;
use crate::recording::{Mode, Taken};
use crate::shared::fmt_local;
use crate::ui::views::{MonitorTab, RecState};
use crate::worker::{Req, Resp, Started};

const READ_EVERY: Duration = Duration::from_secs(1);
/// How long closing DBZ waits for the recordings to stop.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// How to put back a server the Server Monitor records (`monitor_restore.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestoreEntry {
    /// `ConnConfig::server_key`.
    pub server: String,
    /// The connection's name, for the message after a crash.
    pub conn: String,
    pub steps: Vec<String>,
}

/// A server being recorded, from the Start confirmation on.
pub(super) struct Live {
    tab: u64,
    cid: u64,
    restore: Vec<String>,
    /// Record everything (the server's own logging), not Live.
    full: bool,
    /// The server said recording is on; until then there is nothing to stop yet.
    started: bool,
    last_read: Option<Instant>,
    reading: bool,
    stopping: bool,
    /// The monitor's connection broke: no more reads, Stop runs on a new one.
    lost: bool,
}

/// The recordings: full ones by server (one per server), Live ones by tab.
#[derive(Default)]
pub(super) struct Recordings {
    active: HashMap<String, Live>,
}

/// The key of a recording in [`Recordings`].
fn record_key(server: &str, tab: u64, full: bool) -> String {
    if full {
        server.to_string()
    } else {
        format!("live|{}", tab)
    }
}

impl Recordings {
    /// The connection of another tab that records server `key`.
    fn other_recorder(&self, key: &str, tab: u64) -> Option<u64> {
        self.active.get(key).filter(|l| l.tab != tab).map(|l| l.cid)
    }

    /// Servers recorded from tabs that are closed now.
    fn orphans(&self, open: &[u64]) -> Vec<String> {
        self.active.iter().filter(|(_, l)| l.started && !l.stopping && !open.contains(&l.tab)).map(|(k, _)| k.clone()).collect()
    }

    /// The tabs whose recording is due a read.
    fn due(&self, now: Instant) -> Vec<u64> {
        let ready = |l: &&Live| l.started && !l.reading && !l.stopping && !l.lost && l.last_read.is_none_or(|t| now.duration_since(t) >= READ_EVERY);
        self.active.values().filter(ready).map(|l| l.tab).collect()
    }

    /// A recording still needs the worker of tab `tab`, even when the tab is closed.
    pub(super) fn holds_tab(&self, tab: u64) -> bool {
        self.active.values().any(|l| l.tab == tab)
    }

    fn key_of(&self, tab: u64) -> Option<String> {
        self.active.iter().find(|(_, l)| l.tab == tab).map(|(k, _)| k.clone())
    }

    fn live_mut(&mut self, tab: u64) -> Option<&mut Live> {
        self.active.values_mut().find(|l| l.tab == tab)
    }
}

impl Dbz {
    fn monitor_of(&mut self, tab: u64) -> Option<&mut MonitorTab> {
        match self.ws.tab_mut(tab) {
            Some(Tab::Monitor(m)) => Some(m),
            _ => None,
        }
    }

    /// The server key and name of connection `cid`.
    fn server_of(&self, cid: u64) -> Option<(String, String)> {
        self.ws.conn(cid).map(|c| (c.cfg.server_key(), c.cfg.name.clone()))
    }

    /// Start: Live at once; Record everything once per server, after the user agreed.
    pub(super) fn record_start(&mut self, tab: u64) {
        let Some((cid, full)) = self.monitor_of(tab).map(|m| (m.cid, m.log.full)) else { return };
        if !full {
            return self.record_start_confirmed(tab);
        }
        let Some((key, name)) = self.server_of(cid) else { return };
        if let Some(other) = self.recordings.other_recorder(&key, tab) {
            let other = self.server_of(other).map(|(_, n)| n).unwrap_or_default();
            return self.alert("Server Monitor", format!("{} is already recording this server.", other));
        }
        let msg = format!("Recording turns on statement logging on the server of {} for all sessions until Stop. It slows a busy server and grows its log.\n\nStart recording?", name);
        self.confirm("Start Recording", msg, Confirm::StartRecording(tab));
    }

    pub(super) fn record_start_confirmed(&mut self, tab: u64) {
        let Some((cid, full)) = self.monitor_of(tab).map(|m| (m.cid, m.log.full)) else { return };
        let Some((server, _)) = self.server_of(cid) else { return };
        if let Some(m) = self.monitor_of(tab) {
            (m.log.state, m.log.error) = (RecState::Starting, None);
            m.log.warnings.clear();
        }
        let key = record_key(&server, tab, full);
        let live = Live { tab, cid, restore: vec![], full, started: false, last_read: None, reading: false, stopping: false, lost: false };
        self.recordings.active.insert(key.clone(), live);
        let mode = if full { Mode::Full } else { Mode::Live };
        if !self.monitor_send(tab, cid, Req::RecordStart(mode)) {
            self.recordings.active.remove(&key);
            if let Some(m) = self.monitor_of(tab) {
                (m.log.state, m.log.error) = (RecState::Off, Some("Could not open the monitor's connection.".into()));
            }
        }
    }

    pub(super) fn record_started(&mut self, tab: u64, result: Result<Started, DbError>) {
        let Some(key) = self.recordings.key_of(tab) else { return };
        let started = match result {
            Ok(s) => s,
            Err(e) => {
                self.recordings.active.remove(&key);
                if let Some(m) = self.monitor_of(tab) {
                    (m.log.state, m.log.error) = (RecState::Off, Some(e.to_string()));
                }
                return;
            }
        };
        let cid = self.recordings.live_mut(tab).map(|l| {
            (l.restore, l.started) = (started.restore.clone(), true);
            l.cid
        });
        if !started.restore.is_empty() {
            self.remember_restore(&key, cid.unwrap_or_default(), started.restore);
        }
        // A tab closed meanwhile leaves an orphan that the next step stops.
        if let Some(m) = self.monitor_of(tab) {
            m.log.state = RecState::On { since: fmt_local(SystemTime::now()).get(11..).unwrap_or_default().to_string() };
            m.log.warn(started.warnings);
        }
    }

    /// Each frame: stops the recordings of closed tabs and reads the ones that are due.
    pub(super) fn recording_step(&mut self, ctx: &egui::Context) {
        let open: Vec<u64> = self.ws.tabs.iter().filter(|t| matches!(t, Tab::Monitor(_))).map(Tab::id).collect();
        for key in self.recordings.orphans(&open) {
            self.stop_key(&key);
        }
        let now = Instant::now();
        for tab in self.recordings.due(now) {
            self.read_now(tab, now);
        }
        if !self.recordings.active.is_empty() {
            ctx.request_repaint_after(READ_EVERY);
        }
    }

    fn read_now(&mut self, tab: u64, now: Instant) {
        let Some(cid) = self.recordings.live_mut(tab).map(|l| l.cid) else { return };
        let sent = self.monitor_send(tab, cid, Req::RecordRead);
        if let Some(l) = self.recordings.live_mut(tab) {
            (l.reading, l.last_read) = (sent, Some(now));
        }
    }

    pub(super) fn recorded(&mut self, tab: u64, result: Result<Taken, DbError>) {
        if let Some(l) = self.recordings.live_mut(tab) {
            l.reading = false;
        }
        let Some(m) = self.monitor_of(tab) else { return };
        match result {
            Ok(taken) => {
                m.log.push(taken.events);
                m.log.warn(taken.warnings);
                m.log.error = None;
            }
            Err(e) => m.log.error = Some(e.to_string()),
        }
    }

    /// The connection of tab `tab` broke while recording.
    pub(super) fn recording_lost(&mut self, tab: u64, why: &str) {
        let Some(l) = self.recordings.live_mut(tab) else {
            // A Stop of steps left by an earlier run could not connect.
            if let Some(m) = self.monitor_of(tab).filter(|m| m.log.state == RecState::Stopping) {
                (m.log.state, m.log.error) = (RecState::Off, Some(format!("Can't connect: {}", why)));
            }
            return;
        };
        (l.lost, l.reading, l.stopping) = (true, false, false);
        if !l.started || !l.full {
            // Nothing to put back: Start never reached the server, or it was Live.
            if let Some(key) = self.recordings.key_of(tab) {
                self.recordings.active.remove(&key);
            }
            if let Some(m) = self.monitor_of(tab) {
                (m.log.state, m.log.error) = (RecState::Off, Some(format!("The monitor's connection was lost ({}). Press Start to go on.", why)));
            }
            return;
        }
        if self.monitor_of(tab).is_none() {
            // Its tab is closed, so nobody can press Stop: the saved steps are offered
            // again when the connection opens, instead of retrying here forever.
            if let Some(key) = self.recordings.key_of(tab) {
                self.recordings.active.remove(&key);
            }
            self.status = format!("Server Monitor could not stop recording ({}). It is offered again on the next connect.", why);
            return;
        }
        if let Some(m) = self.monitor_of(tab) {
            m.log.state = RecState::Lost;
            m.log.error = Some(format!("The monitor's connection was lost ({}). The server may still be recording: press Stop to put its settings back.", why));
        }
    }

    /// Stop: the tab's recording, or one DBZ left on before (crash, lost connection).
    pub(super) fn record_stop(&mut self, tab: u64) {
        if let Some(key) = self.recordings.key_of(tab) {
            return self.stop_key(&key);
        }
        let Some(cid) = self.monitor_of(tab).map(|m| m.cid) else { return };
        self.stop_saved(tab, cid);
    }

    fn stop_key(&mut self, key: &str) {
        let Some(l) = self.recordings.active.get_mut(key).filter(|l| l.started) else { return };
        l.stopping = true;
        let (tab, cid, steps) = (l.tab, l.cid, l.restore.clone());
        if let Some(m) = self.monitor_of(tab) {
            m.log.state = RecState::Stopping;
        }
        if !self.monitor_send(tab, cid, Req::RecordStop(steps)) {
            self.recording_lost(tab, "could not reconnect");
        }
    }

    /// Runs the saved steps for the server of `cid` on tab `tab`'s worker.
    fn stop_saved(&mut self, tab: u64, cid: u64) {
        let Some((key, _)) = self.server_of(cid) else { return };
        let Some(entry) = self.store.load_monitor_restore().into_iter().find(|e| e.server == key) else { return };
        if let Some(m) = self.monitor_of(tab) {
            m.log.state = RecState::Stopping;
        }
        if !self.monitor_send(tab, cid, Req::RecordStop(entry.steps)) {
            if let Some(m) = self.monitor_of(tab) {
                (m.log.state, m.log.error) = (RecState::Off, Some("Could not open the monitor's connection.".into()));
            }
        }
    }

    pub(super) fn record_stopped(&mut self, tab: u64, failed: Vec<(String, String)>) {
        let live_cid = self.recordings.live_mut(tab).map(|l| l.cid);
        let cid = live_cid.or_else(|| self.monitor_of(tab).map(|m| m.cid));
        let key = self.recordings.key_of(tab).or_else(|| cid.and_then(|c| self.server_of(c)).map(|(k, _)| k));
        if let Some(key) = key {
            self.recordings.active.remove(&key);
            // A failed step stays saved, so it is offered again next time.
            if failed.is_empty() {
                self.forget_restore(&key);
            }
        }
        if let Some(m) = self.monitor_of(tab) {
            m.log.clear();
            m.log.warnings.clear();
            (m.log.state, m.log.error) = (RecState::Off, None);
        }
        if !failed.is_empty() {
            let steps: Vec<String> = failed.iter().map(|(sql, e)| format!("{};\n-- {}", sql, e)).collect();
            self.alert("Server Monitor", format!("Stop could not put these settings back. Run them yourself:\n\n{}", steps.join("\n\n")));
        }
    }

    fn remember_restore(&mut self, key: &str, cid: u64, steps: Vec<String>) {
        let conn = self.server_of(cid).map(|(_, n)| n).unwrap_or_default();
        let mut entries = self.store.load_monitor_restore();
        entries.retain(|e| e.server != key);
        entries.push(RestoreEntry { server: key.to_string(), conn, steps });
        if let Err(e) = self.store.save_monitor_restore(&entries) {
            self.status = e;
        }
    }

    fn forget_restore(&mut self, key: &str) {
        let mut entries = self.store.load_monitor_restore();
        let before = entries.len();
        entries.retain(|e| e.server != key);
        if entries.len() == before {
            return;
        }
        if let Err(e) = self.store.save_monitor_restore(&entries) {
            self.status = e;
        }
    }

    /// When a connection opens: a recording DBZ left on for its server is offered to stop.
    pub(super) fn offer_leftover(&mut self, cid: u64) {
        let Some((key, name)) = self.server_of(cid) else { return };
        // Asked again on the next connect rather than over another open dialog.
        if self.recordings.active.contains_key(&key) || self.dialogs.dialog.is_some() {
            return;
        }
        if self.store.load_monitor_restore().iter().any(|e| e.server == key) {
            let msg = format!("Server Monitor was still recording on the server of {} when DBZ closed. Stop it now and put its settings back?", name);
            self.confirm("Server Monitor", msg, Confirm::StopLeftover(cid));
        }
    }

    pub(super) fn stop_leftover(&mut self, cid: u64) {
        // The tab opens without Live, which the same worker's Stop would end.
        if let Some((tab, _)) = self.monitor_tab(cid) {
            self.stop_saved(tab, cid);
        }
    }

    /// Sends Stop for every recording and waits for them, at most [`EXIT_WAIT`] in all.
    /// One that does not answer in time stays saved and is offered again.
    pub(super) fn stop_recordings_before_exit(&mut self) {
        let deadline = Instant::now() + EXIT_WAIT;
        let lives: Vec<(String, u64, u64, Vec<String>)> = self.recordings.active.iter().filter(|(_, l)| l.started && l.full).map(|(k, l)| (k.clone(), l.tab, l.cid, l.restore.clone())).collect();
        let mut waiting = vec![];
        for (key, tab, cid, steps) in lives {
            if self.monitor_send(tab, cid, Req::RecordStop(steps)) {
                waiting.push((key, tab));
            }
        }
        for (key, tab) in waiting {
            let stopped = self.monitors.get(&tab).is_some_and(|link| wait_stopped(link, deadline));
            if stopped {
                self.forget_restore(&key);
            }
        }
    }
}

/// Waits until `deadline` for the worker's answer to Stop; true when every step ran.
fn wait_stopped(link: &MonitorLink, deadline: Instant) -> bool {
    while let Ok((_, resp)) = link.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if let Resp::RecordStopped(failed) = resp {
            return failed.is_empty();
        }
    }
    false
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
