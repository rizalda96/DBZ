//! The Server Monitor's Log page: the recorded events, which of them are shown, and the
//! state of the recording. No egui here.

use std::collections::VecDeque;

use crate::domain::{sort_rows, ActivityEvent, EventKind, ResultSet, Row};
use crate::ui::widgets::GridSel;

/// Events kept; older ones are dropped.
pub const MAX_EVENTS: usize = 10_000;
const COLUMNS: [&str; 8] = ["Time", "Type", "Session", "User", "Database", "Object", "Duration", "Text"];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum RecState {
    #[default]
    Off,
    Starting,
    /// Since the local time shown.
    On { since: String },
    Stopping,
    /// The connection broke while recording: Stop puts the server back on a new one.
    Lost,
}

#[derive(Default)]
pub struct ActivityLog {
    /// Oldest first, each with an id that only grows, so a selection survives drops.
    events: VecDeque<(u64, ActivityEvent)>,
    next_id: u64,
    /// Events dropped to stay within [`MAX_EVENTS`].
    pub dropped: u64,
    /// Shown per kind, in the order of [`EventKind::ALL`].
    pub show: [bool; 7],
    pub search: String,
    /// (column, descending) set by a header click; None: newest first.
    pub sort: Option<(usize, bool)>,
    pub grid_sel: GridSel,
    pub shown: ResultSet,
    /// The id of the event in each shown row.
    shown_ids: Vec<u64>,
    pub state: RecState,
    /// What is not recorded, and how to change that.
    pub warnings: Vec<String>,
    pub error: Option<String>,
    /// The next Start records everything with the server's own logging (needs admin),
    /// not Live.
    pub full: bool,
}

impl ActivityLog {
    pub fn new() -> Self {
        let mut log = ActivityLog { show: [true; 7], ..Default::default() };
        log.apply_view();
        log
    }

    /// Adds what a read brought; the oldest go past [`MAX_EVENTS`].
    pub fn push(&mut self, events: Vec<ActivityEvent>) {
        for e in events {
            self.events.push_back((self.next_id, e));
            self.next_id += 1;
        }
        let over = self.events.len().saturating_sub(MAX_EVENTS);
        self.events.drain(..over);
        self.dropped += over as u64;
        self.apply_view();
    }

    /// Adds warnings not shown yet.
    pub fn warn(&mut self, warnings: Vec<String>) {
        for w in warnings {
            if !self.warnings.contains(&w) {
                self.warnings.push(w);
            }
        }
    }

    /// Empties the log; recording, if on, goes on.
    pub fn clear(&mut self) {
        self.events.clear();
        self.dropped = 0;
        self.grid_sel = GridSel::default();
        self.apply_view();
    }

    /// A header click: ascending, then descending, then newest first again.
    pub fn sort_by(&mut self, col: usize) {
        self.sort = match self.sort {
            Some((c, false)) if c == col => Some((col, true)),
            Some((c, true)) if c == col => None,
            _ => Some((col, false)),
        };
        self.apply_view();
    }

    /// The rows to show after the events, kinds, search or sort changed; the selected
    /// event stays selected when it is still shown.
    pub fn apply_view(&mut self) {
        let selected = self.selected_id();
        let needle = self.search.trim().to_lowercase();
        let mut rows: Vec<Row> = self.events.iter().rev().filter(|(_, e)| self.shows(e)).map(|(id, e)| with_id(row(e), *id)).filter(|r| matches(r, &needle)).collect();
        if let Some((col, desc)) = self.sort {
            sort_rows(&mut rows, col, desc);
        }
        self.shown_ids = rows.iter_mut().map(take_id).collect();
        self.shown = ResultSet { columns: COLUMNS.map(String::from).to_vec(), rows, has_rows: true, ..ResultSet::default() };
        let row = selected.and_then(|id| self.shown_ids.iter().position(|x| *x == id));
        let col = self.grid_sel.cell.map_or(0, |(_, c)| c);
        // A cell open on the selected row stays open on that row.
        let viewing = self.grid_sel.viewing.filter(|v| self.grid_sel.cell.is_some_and(|c| c.0 == v.0)).map(|v| v.1);
        self.grid_sel = GridSel { cell: row.map(|r| (r, col)), viewing: row.zip(viewing), rows: None };
    }

    fn shows(&self, e: &ActivityEvent) -> bool {
        EventKind::ALL.iter().position(|k| *k == e.kind).is_some_and(|i| self.show[i])
    }

    /// The id of the selected event: it stays the same while new events come in.
    pub fn selected_id(&self) -> Option<u64> {
        self.grid_sel.cell.and_then(|(r, _)| self.shown_ids.get(r).copied())
    }

    /// The event of the selected row.
    pub fn selected(&self) -> Option<&ActivityEvent> {
        let id = self.selected_id()?;
        let i = self.events.binary_search_by_key(&id, |(x, _)| *x).ok()?;
        self.events.get(i).map(|(_, e)| e)
    }

    pub fn status(&self) -> String {
        let n = self.events.len();
        let count = format!("{} event{}", n, if n == 1 { "" } else { "s" });
        let dropped = if self.dropped > 0 { format!(" ({} older dropped)", self.dropped) } else { String::new() };
        match &self.state {
            RecState::Off if n == 0 => "Not recording".into(),
            RecState::Off => format!("Not recording  ·  {}{}", count, dropped),
            RecState::Starting => "Starting…".into(),
            RecState::On { since } => format!("{} since {}  ·  {}{}", if self.full { "Recording everything" } else { "Live" }, since, count, dropped),
            RecState::Stopping => "Stopping…".into(),
            RecState::Lost => format!("Connection lost: press Stop  ·  {}{}", count, dropped),
        }
    }
}

fn row(e: &ActivityEvent) -> Row {
    let one_line = e.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let duration = e.duration_ms.map(|ms| format!("{:.1} ms", ms));
    [e.at.clone(), e.kind.label().to_string(), e.session.clone(), e.user.clone(), e.database.clone(), e.object.clone()]
        .into_iter()
        .map(Some)
        .chain([duration, Some(one_line)])
        .collect()
}

/// The event id rides in an extra cell through filtering and sorting.
fn with_id(mut row: Row, id: u64) -> Row {
    row.push(Some(id.to_string()));
    row
}

fn take_id(row: &mut Row) -> u64 {
    row.pop().flatten().and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn matches(row: &Row, needle: &str) -> bool {
    needle.is_empty() || row[..COLUMNS.len()].iter().any(|c| c.as_deref().is_some_and(|v| v.to_lowercase().contains(needle)))
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
