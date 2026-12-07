//! State of a query tab.

use std::time::Duration;

use crate::domain::{sort_rows, ResultSet, ScriptRun};
use crate::sql::Completion;
use crate::ui::widgets::GridSel;

/// `view` of the Summary tab.
pub const SUMMARY_VIEW: usize = usize::MAX;

const HINT: &str = "Write SQL above and press Run (Ctrl+R). Select part of the text to run just that part.";

pub struct QueryTab {
    pub id: u64,
    pub cid: u64,
    pub db: String,
    /// Where unqualified names resolve first (PostgreSQL); empty = the server's default.
    pub schema: String,
    pub title: String,
    pub sql: String,
    pub saved_name: Option<String>,
    pub results: Vec<ResultSet>,
    /// (statement, message) of the statement that failed.
    pub error: Option<(String, String)>,
    pub running: bool,
    pub elapsed: Option<Duration>,
    /// 0 = Message tab, i = results[i - 1], [`SUMMARY_VIEW`] = Summary.
    pub view: usize,
    /// How each statement of the last run went.
    pub summary: Option<ScriptRun>,
    /// The Summary lists only the statements that failed.
    pub errors_only: bool,
    /// The selected cell, picked rows and open cell of the shown result tab.
    pub grid_sel: GridSel,
    /// (result tab, column, descending) the rows were last sorted by; None after a run.
    pub sort: Option<(usize, usize, bool)>,
    pub dirty: bool,
    /// Editor selection as char indices.
    pub selection: Option<(usize, usize)>,
    /// The open suggestion list of the editor.
    pub complete: Option<CompletePopup>,
}

/// The editor's suggestion list.
pub struct CompletePopup {
    pub items: Vec<Completion>,
    pub selected: usize,
    /// Chars the chosen item replaces: the typed word.
    pub start: usize,
    pub end: usize,
    /// Opened with Ctrl+Space: stays open with nothing typed.
    pub forced: bool,
}

impl CompletePopup {
    pub fn new(items: Vec<Completion>, selected: usize, (start, end): (usize, usize), forced: bool) -> Self {
        let selected = selected.min(items.len().saturating_sub(1));
        CompletePopup { items, selected, start, end, forced }
    }

    /// Down / Up, wrapping around.
    pub fn step(&mut self, down: bool, up: bool) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        if down {
            self.selected = (self.selected + 1) % n;
        }
        if up {
            self.selected = (self.selected + n - 1) % n;
        }
    }
}

impl QueryTab {
    pub fn new(id: u64, cid: u64, db: String, sql: String) -> Self {
        QueryTab {
            id,
            cid,
            db,
            schema: String::new(),
            title: "Untitled".into(),
            sql,
            saved_name: None,
            results: vec![],
            error: None,
            running: false,
            elapsed: None,
            view: 0,
            summary: None,
            errors_only: false,
            grid_sel: GridSel::default(),
            sort: None,
            dirty: false,
            selection: None,
            complete: None,
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some_and(|(a, b)| a != b)
    }

    /// The selected text (or everything); None when blank.
    pub fn sql_to_run(&self) -> Option<String> {
        let sql: String = match self.selection {
            Some((a, b)) if a != b => self.sql.chars().skip(a.min(b)).take(a.abs_diff(b)).collect(),
            _ => self.sql.clone(),
        };
        (!sql.trim().is_empty()).then_some(sql)
    }

    /// The Message tab: each statement with its outcome, then the error and time.
    pub fn message_text(&self) -> String {
        let mut msg = String::new();
        for r in &self.results {
            let outcome = if r.has_rows { format!("> OK, {} row(s) returned", r.rows.len()) } else { format!("> Affected rows: {}", r.affected) };
            msg.push_str(&format!("{}\n{}\n\n", r.statement, outcome));
        }
        if let Some((st, e)) = &self.error {
            msg.push_str(&format!("{}\n> {}\n", st, e));
        }
        if let Some(e) = self.elapsed {
            msg.push_str(&format!("> Time: {:.3}s\n", e.as_secs_f64()));
        }
        if msg.is_empty() {
            msg = HINT.into();
        }
        msg
    }

    /// Sorts the shown result tab by column `col`: ascending first, then each click flips it.
    pub fn sort_by(&mut self, col: usize) {
        let desc = matches!(self.sort, Some((v, c, d)) if v == self.view && c == col && !d);
        let Some(set) = self.view.checked_sub(1).and_then(|i| self.results.get_mut(i)) else { return };
        sort_rows(&mut set.rows, col, desc);
        self.sort = Some((self.view, col, desc));
        self.grid_sel = GridSel::default();
    }

    /// (column, descending) of the shown result tab, when it was sorted.
    pub fn sorted(&self) -> Option<(usize, bool)> {
        self.sort.filter(|(v, _, _)| *v == self.view).map(|(_, c, d)| (c, d))
    }

    /// Rows in the result tab being shown (0 on the Message and Summary tabs).
    pub fn shown_rows(&self) -> usize {
        self.result_view().map(|r| r.rows.len()).unwrap_or(0)
    }

    /// The result set whose tab is shown, if a result tab is.
    pub fn result_view(&self) -> Option<&ResultSet> {
        self.view.checked_sub(1).and_then(|i| self.results.get(i))
    }

    /// The tab a finished run opens on: its first rows when it ran through, else the
    /// Summary (which also shows the statement that failed).
    pub fn outcome_view(&self) -> usize {
        let rows = self.results.iter().position(|r| r.has_rows).filter(|_| self.error.is_none());
        rows.map_or(SUMMARY_VIEW, |i| i + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{CompletePopup, QueryTab, SUMMARY_VIEW};
    use crate::domain::ResultSet;
    use crate::sql::{Completion, ItemKind};

    #[test]
    fn the_suggestion_choice_wraps_around() {
        let item = |l: &str| Completion { label: l.into(), insert: l.into(), kind: ItemKind::Table, detail: String::new() };
        let mut p = CompletePopup::new(vec![item("a"), item("b")], 9, (0, 1), false);
        assert_eq!(p.selected, 1);
        p.step(true, false);
        assert_eq!(p.selected, 0);
        p.step(false, true);
        assert_eq!(p.selected, 1);
    }

    #[test]
    fn sort_toggles_and_follows_the_result_tab() {
        let mut t = QueryTab::new(1, 1, "db".into(), String::new());
        let rows = ["2", "10", "1"].iter().map(|v| vec![Some(v.to_string())]).collect();
        t.results = vec![ResultSet { columns: vec!["n".into()], rows, has_rows: true, ..Default::default() }];
        t.view = 1;
        t.sort_by(0);
        assert_eq!(t.sorted(), Some((0, false)));
        assert_eq!(t.results[0].rows[0][0].as_deref(), Some("1"));
        t.sort_by(0);
        assert_eq!(t.sorted(), Some((0, true)));
        assert_eq!(t.results[0].rows[0][0].as_deref(), Some("10"));
        t.view = 0;
        assert_eq!(t.sorted(), None);
    }

    #[test]
    fn a_run_opens_its_rows_or_the_summary() {
        let mut t = QueryTab::new(1, 1, "db".into(), String::new());
        let rows = ResultSet { has_rows: true, ..Default::default() };
        t.results = vec![ResultSet::default(), rows];
        assert_eq!(t.outcome_view(), 2);
        t.error = Some(("SELECT x".into(), "boom".into()));
        assert_eq!(t.outcome_view(), SUMMARY_VIEW);
        t.error = None;
        t.results = vec![ResultSet::default()];
        assert_eq!(t.outcome_view(), SUMMARY_VIEW);
        t.view = SUMMARY_VIEW;
        assert_eq!(t.shown_rows(), 0);
    }
}
