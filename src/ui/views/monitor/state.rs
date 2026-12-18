//! The Server Monitor tab: what the server last said its sessions run, how often to ask
//! again, which of them are shown, and the selected row's statement in the panel under
//! the list. No egui here.

use std::time::{Duration, Instant};

use super::log_state::ActivityLog;
use crate::ui::views::QueryTab;
use crate::domain::{sort_rows, ResultSet};
use crate::ui::widgets::GridSel;

/// The auto refresh choices, in seconds; None refreshes only on request.
pub const INTERVALS: [Option<u64>; 5] = [None, Some(1), Some(2), Some(5), Some(10)];
const DEFAULT_INTERVAL: u64 = 2;

pub struct MonitorTab {
    pub id: u64,
    pub cid: u64,
    /// 0 Log, 1 Sessions.
    pub page: usize,
    pub log: ActivityLog,
    /// Seconds between refreshes; None: only when asked.
    pub every: Option<u64>,
    /// Leave out the sessions with no statement to show (the server does). An idle
    /// session that ran a query still shows it, so a quick query does not vanish.
    pub hide_empty: bool,
    /// Text a shown row has in one of its cells, any case.
    pub filter: String,
    /// (column, descending) the shown rows are sorted by; None keeps the server's order,
    /// longest running first.
    pub sort: Option<(usize, bool)>,
    pub grid_sel: GridSel,
    /// The last list as the server sent it.
    list: ResultSet,
    /// `list` filtered and sorted.
    pub shown: ResultSet,
    pub error: Option<String>,
    /// A request is on its way.
    pub waiting: bool,
    /// When the last request went out; None asks at once.
    asked: Option<Instant>,
    /// Local time of the last answer.
    pub refreshed: Option<String>,
    /// The panel under the list: the selected row's statement, run like a query tab
    /// (its results come back here by this tab's id).
    pub query: QueryTab,
    /// The row `query` was loaded from.
    detail_of: Option<String>,
    /// The panel's tab: 0 SQL, 1 Result.
    pub detail_page: usize,
}

impl MonitorTab {
    pub fn new(id: u64, cid: u64) -> Self {
        MonitorTab {
            id,
            cid,
            page: 0,
            log: ActivityLog::new(),
            every: Some(DEFAULT_INTERVAL),
            hide_empty: false,
            filter: String::new(),
            sort: None,
            grid_sel: GridSel::default(),
            list: ResultSet::default(),
            shown: ResultSet::default(),
            error: None,
            waiting: false,
            asked: None,
            refreshed: None,
            query: QueryTab::new(id, cid, String::new(), String::new()),
            detail_of: None,
            detail_page: 0,
        }
    }

    /// The statement of the selected row of the shown page: (row key, SQL, database).
    fn selected_statement(&self) -> Option<(String, String, String)> {
        if self.page == 0 {
            let (id, e) = (self.log.selected_id()?, self.log.selected()?);
            return Some((format!("log|{}", id), e.text.clone(), e.database.clone()));
        }
        let row = self.shown.rows.get(self.grid_sel.cell?.0)?;
        let cell = |i: usize| row.get(i).cloned().flatten().unwrap_or_default();
        Some((format!("session|{}|{}", cell(0), cell(7)), cell(7), cell(3)))
    }

    /// Loads the selected row's statement into the panel when another row is selected;
    /// edits and results stay while the same one is. False when no row is selected.
    pub fn follow_selection(&mut self) -> bool {
        let Some((key, sql, db)) = self.selected_statement() else {
            self.detail_of = None;
            return false;
        };
        // A run on its way lands in this editor; the new row loads once it is back.
        if self.detail_of.as_deref() != Some(key.as_str()) && !self.query.running {
            self.query = QueryTab::new(self.id, self.cid, db, sql);
            (self.detail_of, self.detail_page) = (Some(key), 0);
        }
        true
    }

    /// How long until the list should be asked for again; None while an answer is
    /// awaited or when it refreshes only on request.
    pub fn due_in(&self, now: Instant) -> Option<Duration> {
        if self.waiting {
            return None;
        }
        let Some(asked) = self.asked else { return Some(Duration::ZERO) };
        let every = Duration::from_secs(self.every?);
        Some(every.saturating_sub(now.saturating_duration_since(asked)))
    }

    /// A request went out at `now`.
    pub fn sent(&mut self, now: Instant) {
        self.waiting = true;
        self.asked = Some(now);
    }

    /// Asks again as soon as the answer on its way, if any, is in.
    pub fn refresh_now(&mut self) {
        self.asked = None;
    }

    /// The server's answer, or why there is none, at local time `at`. A failed refresh
    /// keeps the last list on screen.
    pub fn arrived(&mut self, result: Result<ResultSet, String>, at: String) {
        self.waiting = false;
        self.refreshed = Some(at);
        match result {
            Ok(list) => {
                self.list = list;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.apply_view();
    }

    /// A header click: ascending, then descending, then the server's order again.
    pub fn sort_by(&mut self, col: usize) {
        self.sort = match self.sort {
            Some((c, false)) if c == col => Some((col, true)),
            Some((c, true)) if c == col => None,
            _ => Some((col, false)),
        };
        self.apply_view();
    }

    /// Filters and sorts the last list again, after it or the filter or sort changed.
    pub fn apply_view(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let hit = |cell: &Option<String>| cell.as_deref().is_some_and(|v| v.to_lowercase().contains(&needle));
        let mut rows: Vec<_> = self.list.rows.iter().filter(|row| needle.is_empty() || row.iter().any(hit)).cloned().collect();
        if let Some((col, desc)) = self.sort {
            sort_rows(&mut rows, col, desc);
        }
        // The selection stays on its session, wherever the refresh put it.
        let selected = self.grid_sel.cell.and_then(|(r, c)| Some((self.shown.rows.get(r)?.first()?.clone(), c)));
        let at = selected.and_then(|(id, c)| rows.iter().position(|row| row.first() == Some(&id)).map(|r| (r, c)));
        if at != self.grid_sel.cell {
            self.grid_sel = GridSel { cell: at, ..GridSel::default() };
        }
        self.shown = ResultSet { columns: self.list.columns.clone(), rows, has_rows: true, ..ResultSet::default() };
    }

    /// The session count and the time of the last refresh, for the toolbar.
    pub fn status(&self) -> String {
        let n = self.shown.rows.len();
        let total = self.list.rows.len();
        let sessions = if n == total { format!("{} session{}", n, if n == 1 { "" } else { "s" }) } else { format!("{} of {} sessions", n, total) };
        match &self.refreshed {
            Some(at) => format!("{}  ·  refreshed {}", sessions, at.get(11..).unwrap_or(at)),
            None => "Loading…".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::MonitorTab;
    use crate::domain::ResultSet;

    fn list(rows: &[[&str; 3]]) -> ResultSet {
        let columns = ["Id", "User", "Query"].map(String::from).to_vec();
        ResultSet { columns, rows: rows.iter().map(|r| r.iter().map(|c| Some(c.to_string())).collect()).collect(), ..ResultSet::default() }
    }

    #[test]
    fn asks_at_once_then_every_interval_but_never_twice_at_a_time() {
        let mut t = MonitorTab::new(1, 1);
        assert!(!t.hide_empty, "every session shows, also those that ran nothing yet");
        let start = Instant::now();
        assert_eq!(t.due_in(start), Some(Duration::ZERO));
        t.sent(start);
        assert_eq!(t.due_in(start + Duration::from_secs(9)), None, "an answer is awaited");
        t.arrived(Ok(list(&[])), "2026-12-18 10:00:01".into());
        assert_eq!(t.due_in(start + Duration::from_millis(500)), Some(Duration::from_millis(1500)));
        assert_eq!(t.due_in(start + Duration::from_secs(5)), Some(Duration::ZERO));
        t.every = None;
        assert_eq!(t.due_in(start + Duration::from_secs(5)), None, "only on request");
        t.refresh_now();
        assert_eq!(t.due_in(start + Duration::from_secs(5)), Some(Duration::ZERO));
    }

    #[test]
    fn the_filter_and_sort_stay_over_refreshes() {
        let mut t = MonitorTab::new(1, 1);
        t.arrived(Ok(list(&[["7", "app", "SELECT 1"], ["12", "etl", "UPDATE orders"], ["3", "app", "select 2"]])), "2026-12-18 10:00:01".into());
        t.filter = "SELECT".into();
        t.sort_by(0);
        let ids = |t: &MonitorTab| t.shown.rows.iter().map(|r| r[0].clone().unwrap_or_default()).collect::<Vec<_>>();
        assert_eq!(ids(&t), ["3", "7"]);
        assert_eq!(t.status(), "2 of 3 sessions  ·  refreshed 10:00:01");
        t.arrived(Ok(list(&[["20", "app", "SELECT now()"], ["7", "app", "SELECT 1"]])), "2026-12-18 10:00:03".into());
        assert_eq!(ids(&t), ["7", "20"], "numbers sort by value");
        t.sort_by(0);
        t.sort_by(0);
        assert_eq!((t.sort, ids(&t)), (None, vec!["20".to_string(), "7".to_string()]), "back to the server's order");
    }

    #[test]
    fn the_selected_session_stays_selected_and_feeds_the_panel() {
        let mut t = MonitorTab::new(1, 1);
        t.page = 1;
        assert!(!t.follow_selection());
        let row = |id: &str, sql: &str| [id, "app", "", "sales", "idle", "", "5", sql].map(|c| Some(c.to_string())).to_vec();
        let set = |rows: Vec<Vec<Option<String>>>| ResultSet { columns: vec![String::new(); 8], rows, ..ResultSet::default() };
        t.arrived(Ok(set(vec![row("7", "select 1"), row("9", "update orders set paid = 1")])), "2026-12-18 10:00:01".into());
        t.grid_sel.cell = Some((1, 7));
        assert!(t.follow_selection());
        assert_eq!((t.query.sql.as_str(), t.query.db.as_str(), t.query.id), ("update orders set paid = 1", "sales", 1));
        t.query.sql.push_str(" where id = 3");
        t.arrived(Ok(set(vec![row("9", "update orders set paid = 1"), row("7", "select 1")])), "2026-12-18 10:00:03".into());
        assert_eq!(t.grid_sel.cell, Some((0, 7)), "session 9 moved up");
        assert!(t.follow_selection());
        assert!(t.query.sql.ends_with("where id = 3"), "edits stay while the same statement is selected");
        t.detail_page = 1;
        t.grid_sel.cell = Some((1, 7));
        t.follow_selection();
        assert_eq!((t.query.sql.as_str(), t.detail_page), ("select 1", 0), "another row opens on its SQL");
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_list() {
        let mut t = MonitorTab::new(1, 1);
        t.arrived(Ok(list(&[["7", "app", "SELECT 1"]])), "2026-12-18 10:00:01".into());
        t.grid_sel.cell = Some((0, 2));
        t.arrived(Err("permission denied".into()), "2026-12-18 10:00:03".into());
        assert_eq!((t.shown.rows.len(), t.error.as_deref()), (1, Some("permission denied")));
        t.arrived(Ok(list(&[])), "2026-12-18 10:00:05".into());
        assert_eq!((t.error, t.grid_sel.cell), (None, None));
    }
}
