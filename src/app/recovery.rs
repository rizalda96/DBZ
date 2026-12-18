//! Recovery of unsaved query tabs. Their text is written to `recovery.json` every few
//! seconds and on exit, and the file is kept when the app closes with them still open
//! (or crashes). On the next start the Recovery dialog offers them back; OK reopens the
//! ticked ones in query tabs, which opens their connections.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Dbz, Dialog, Sel, Tab, Workspace};
use crate::domain::DbKind;

/// How often the open queries are compared with the file.
const EVERY: Duration = Duration::from_secs(2);

/// One unsaved query tab as written to the recovery file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecoveryEntry {
    pub title: String,
    /// The saved query it was opened from, so Save writes back to it.
    #[serde(default)]
    pub saved_name: Option<String>,
    pub cid: u64,
    /// The connection's name and kind: shown in the dialog, and used to find the
    /// connection again when no connection has `cid` any more.
    pub conn: String,
    pub kind: DbKind,
    pub db: String,
    #[serde(default)]
    pub schema: String,
    pub sql: String,
}

/// What the recovery file holds now, and when the open queries were last compared.
pub(super) struct Autosave {
    checked: Instant,
    written: Vec<RecoveryEntry>,
}

impl Autosave {
    /// `on_disk`: the entries read at start.
    pub(super) fn new(on_disk: Vec<RecoveryEntry>) -> Self {
        Autosave { checked: Instant::now(), written: on_disk }
    }
}

/// The query tabs that would lose work if the app closed now.
pub(super) fn snapshot(ws: &Workspace) -> Vec<RecoveryEntry> {
    let unsaved = ws.tabs.iter().filter(|t| t.has_unsaved()).filter_map(|t| match t {
        Tab::Query(q) => Some(q),
        _ => None,
    });
    unsaved
        .filter_map(|q| {
            let c = ws.conn(q.cid)?;
            let (conn, kind) = (c.cfg.name.clone(), c.cfg.kind);
            Some(RecoveryEntry { title: q.title.clone(), saved_name: q.saved_name.clone(), cid: q.cid, conn, kind, db: q.db.clone(), schema: q.schema.clone(), sql: q.sql.clone() })
        })
        .collect()
}

/// The connection an entry belongs to: same id and kind, else same name and kind.
pub(super) fn find_conn(ws: &Workspace, e: &RecoveryEntry) -> Option<u64> {
    let by_id = ws.conns.iter().find(|c| c.cfg.id == e.cid && c.cfg.kind == e.kind);
    by_id.or_else(|| ws.conns.iter().find(|c| c.cfg.name == e.conn && c.cfg.kind == e.kind)).map(|c| c.cfg.id)
}

impl Dbz {
    /// Opens the Recovery dialog when the last run left unsaved queries behind.
    pub(super) fn offer_recovery(&mut self, entries: &[RecoveryEntry]) {
        if !entries.is_empty() {
            self.dialogs.dialog = Some(Dialog::Recovery(entries.iter().map(|e| (true, e.clone())).collect()));
        }
    }

    /// Until the user answers, the file keeps what the last run left.
    fn recovery_pending(&self) -> bool {
        matches!(self.dialogs.dialog, Some(Dialog::Recovery(_)))
    }

    /// Each frame: rewrites the file when the unsaved queries changed, at most every
    /// [`EVERY`]; keeps frames coming so the last keystrokes get written too.
    pub(super) fn autosave_step(&mut self, ctx: &eframe::egui::Context) {
        if self.recovery_pending() {
            return;
        }
        if !self.autosave.written.is_empty() || self.ws.tabs.iter().any(|t| matches!(t, Tab::Query(_))) {
            ctx.request_repaint_after(EVERY);
        }
        if self.autosave.checked.elapsed() >= EVERY {
            self.autosave_now();
        }
    }

    /// Writes the unsaved queries now (on exit, after the Recovery dialog).
    pub(super) fn autosave_now(&mut self) {
        if self.recovery_pending() {
            return;
        }
        self.autosave.checked = Instant::now();
        let snap = snapshot(&self.ws);
        if snap == self.autosave.written {
            return;
        }
        match self.store.save_recovery(&snap) {
            Ok(()) => self.autosave.written = snap,
            Err(e) => self.status = e,
        }
    }

    /// The Recovery dialog's answer: reopens `entries` (none on Cancel); the file then
    /// holds just what is open again.
    pub(super) fn recover(&mut self, entries: Vec<RecoveryEntry>) {
        let mut lost = vec![];
        for e in entries {
            match find_conn(&self.ws, &e) {
                Some(cid) => self.reopen_query(cid, e),
                None => lost.push(format!("{} ({})", e.title, e.conn)),
            }
        }
        self.autosave_now();
        if !lost.is_empty() {
            self.alert("Recovery", format!("These queries belong to connections that no longer exist:\n{}", lost.join("\n")));
        }
    }

    fn reopen_query(&mut self, cid: u64, e: RecoveryEntry) {
        self.ids.query_counter += 1;
        let mut q = self.editor_state(cid, e.db, e.sql);
        if !e.schema.is_empty() {
            q.schema = e.schema;
        }
        q.title = e.title;
        q.saved_name = e.saved_name;
        q.dirty = true;
        let (db, schema) = (q.db.clone(), q.schema.clone());
        self.push_editor_tab(Tab::Query(q));
        self.reveal_db(cid, db, schema);
    }

    /// Opens the tree down to `db` and `schema` (if any) and selects it: now, or when
    /// the connection has listed its databases.
    fn reveal_db(&mut self, cid: u64, db: String, schema: String) {
        let Some(c) = self.ws.conn_mut(cid) else { return };
        c.reveal = Some((db, schema));
        self.reveal_pending(cid);
    }

    /// What `reveal_db` asked for, once the databases are listed; a database that is
    /// gone is skipped. The active tab stays: the reopened queries keep the focus.
    pub(super) fn reveal_pending(&mut self, cid: u64) {
        let Some(c) = self.ws.conn_mut(cid).filter(|c| !c.dbs.is_empty()) else { return };
        let Some((db, schema)) = c.reveal.take().filter(|(db, _)| c.db(db).is_some()) else { return };
        self.open_db(cid, db.clone());
        if schema.is_empty() {
            return;
        }
        if let Some(d) = self.ws.db_mut(cid, &db) {
            d.open_schemas.insert(schema.clone());
        }
        self.ws.sel = Sel::in_schema(cid, db, Some(schema), None);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{find_conn, snapshot};
    use crate::app::{ConnState, ObjMode, Sel, Tab, Workspace};
    use crate::domain::{ConnConfig, DbKind};
    use crate::ui::views::QueryTab;

    fn ws(tabs: Vec<Tab>) -> Workspace {
        let mut cfg = ConnConfig::blank(7, DbKind::PostgreSql);
        cfg.name = "local".into();
        Workspace { conns: vec![ConnState::new(cfg)], sel: Sel::default(), tabs, active: 0, mode: ObjMode::Tables, ddl_cache: HashMap::new() }
    }

    fn query(id: u64, sql: &str, dirty: bool) -> Tab {
        let mut q = QueryTab::new(id, 7, "postgres".into(), sql.into());
        q.schema = "public".into();
        q.dirty = dirty;
        Tab::Query(q)
    }

    #[test]
    fn keeps_only_edited_queries_with_text() {
        let w = ws(vec![query(1, "select 1", true), query(2, "select 2", false), query(3, "  ", true)]);
        let snap = snapshot(&w);
        assert_eq!(snap.len(), 1);
        let e = &snap[0];
        assert_eq!((e.title.as_str(), e.conn.as_str(), e.kind, e.db.as_str(), e.schema.as_str(), e.sql.as_str()), ("Untitled", "local", DbKind::PostgreSql, "postgres", "public", "select 1"));
    }

    #[test]
    fn finds_the_connection_by_id_then_by_name() {
        let w = ws(vec![query(1, "select 1", true)]);
        let mut e = snapshot(&w).remove(0);
        assert_eq!(find_conn(&w, &e), Some(7));
        e.cid = 99;
        assert_eq!(find_conn(&w, &e), Some(7));
        e.conn = "gone".into();
        assert_eq!(find_conn(&w, &e), None);
        e.cid = 7;
        e.kind = DbKind::MySql;
        assert_eq!(find_conn(&w, &e), None);
    }
}
