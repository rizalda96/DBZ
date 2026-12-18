//! State of a table data tab: loaded rows, edits and paging. No egui here, so the
//! edit-to-SQL logic can be tested directly.

use std::time::{Duration, Instant};

use super::cell_edit::CellEdit;
use super::cell_pick::{CellPos, Selection};
use super::filter_state::ValueEdit;
use super::find_state::FindState;
use crate::domain::{Cell, DbKind, FieldDef, Filter, Row};
use crate::sql::{dialect_for, eq_condition, insert_row, Dialect};
use crate::worker::{PageQuery, Req};

const PAGE_SIZE: usize = 1000;
/// The page sizes the footer's settings offer.
pub const PAGE_SIZES: [usize; 6] = [100, 200, 500, 1000, 5000, 10000];

pub struct RowState {
    /// The row as loaded; None for a row added in the grid.
    pub orig: Option<Row>,
    pub cur: Row,
    pub deleted: bool,
}

impl RowState {
    pub fn loaded(row: Row) -> Self {
        RowState { orig: Some(row.clone()), cur: row, deleted: false }
    }

    pub fn changed(&self) -> bool {
        self.deleted || self.orig.as_ref() != Some(&self.cur)
    }
}

pub struct DataTab {
    pub id: u64,
    pub cid: u64,
    pub db: String,
    pub table: String,
    pub is_view: bool,
    pub kind: DbKind,
    pub fields: Vec<FieldDef>,
    pub columns: Vec<String>,
    pub rows: Vec<RowState>,
    /// The active cell: what is typed goes there.
    pub sel: Option<CellPos>,
    /// Several selected cells, by two opposite corners; the first is where it started.
    pub block: Option<(CellPos, CellPos)>,
    /// The primary button is held since it went down on a cell.
    pub dragging: bool,
    /// What was selected before each of the last two presses on a cell.
    pub before_press: [Selection; 2],
    /// Whole rows picked in the gutter: (where the pick started, where it ends).
    pub row_pick: Option<(usize, usize)>,
    pub editing: Option<CellEdit>,
    /// The grid takes the keyboard at the end of this frame.
    pub take_keys: bool,
    /// What the last fill, paste or edit did or refused, for the status bar.
    pub notice: Option<String>,
    /// The visual filter as the user builds it; `filter_applied` is its WHERE after Apply.
    pub filter: Filter,
    pub filter_applied: String,
    /// The open value dialog of a filter condition.
    pub value_edit: Option<ValueEdit>,
    pub show_filter: bool,
    /// The filter's height once its bottom edge is dragged; None fits the conditions.
    pub filter_height: Option<f32>,
    pub order: Option<(String, bool)>,
    pub limit: usize,
    pub offset: usize,
    pub total: Option<u64>,
    pub loading: bool,
    pub saving: bool,
    pub last_sql: String,
    pub error: Option<String>,
    pub elapsed: Option<Duration>,
    /// When the rows last came back from the server.
    pub refreshed: Option<Instant>,
    /// The footer's page box while it is being typed in.
    pub page_text: String,
    pub scroll_to: Option<usize>,
    /// Scroll this cell into view sideways once it is drawn.
    pub show_cell: Option<CellPos>,
    /// The find bar (Ctrl+F) over the loaded rows.
    pub find: FindState,
    /// One record at a time, as a form, instead of the grid.
    pub form: bool,
}

impl DataTab {
    pub fn new(id: u64, cid: u64, kind: DbKind, db: String, table: String) -> Self {
        DataTab {
            id,
            cid,
            db,
            table,
            is_view: false,
            kind,
            fields: vec![],
            columns: vec![],
            rows: vec![],
            sel: None,
            block: None,
            dragging: false,
            before_press: Default::default(),
            row_pick: None,
            editing: None,
            take_keys: false,
            notice: None,
            filter: Filter::default(),
            filter_applied: String::new(),
            value_edit: None,
            show_filter: false,
            filter_height: None,
            order: None,
            limit: PAGE_SIZE,
            offset: 0,
            total: None,
            loading: false,
            saving: false,
            last_sql: String::new(),
            error: None,
            elapsed: None,
            refreshed: None,
            page_text: String::new(),
            scroll_to: None,
            show_cell: None,
            find: FindState::default(),
            form: false,
        }
    }

    pub(super) fn dialect(&self) -> &'static dyn Dialect {
        dialect_for(self.kind)
    }

    /// Marks the tab as loading and returns the request for the current page.
    pub fn reload_req(&mut self) -> Req {
        self.loading = true;
        let page = PageQuery { table: self.table.clone(), filter: self.filter_applied.clone(), order: self.order.clone(), limit: self.limit, offset: self.offset };
        Req::TableData { tab: self.id, db: self.db.clone(), page }
    }

    pub fn dirty(&self) -> bool {
        self.rows.iter().any(|r| r.changed())
    }

    /// Identifies `row` by its key columns, or by every column when there is no key.
    fn where_for(&self, row: &Row) -> String {
        let keys: Vec<usize> = self.fields.iter().filter(|f| f.key).filter_map(|f| self.columns.iter().position(|c| c == &f.name)).collect();
        let idx: Vec<usize> = if keys.is_empty() { (0..self.columns.len()).collect() } else { keys };
        idx.iter().map(|&i| eq_condition(self.dialect(), &self.columns[i], &row[i])).collect::<Vec<_>>().join(" AND ")
    }

    /// INSERT / UPDATE / DELETE statements for every pending edit.
    pub fn change_statements(&self) -> Vec<String> {
        let d = self.dialect();
        let t = d.quote_ident(&self.table);
        let lim = if self.fields.iter().any(|f| f.key) { "" } else { d.single_row_limit() };
        self.rows
            .iter()
            .filter_map(|r| match (&r.orig, r.deleted) {
                (Some(o), true) => Some(format!("DELETE FROM {} WHERE {}{}", t, self.where_for(o), lim)),
                (Some(o), false) if o != &r.cur => Some(format!("UPDATE {} SET {} WHERE {}{}", t, self.set_list(o, &r.cur), self.where_for(o), lim)),
                (None, false) => Some(self.insert_for(&r.cur)),
                _ => None,
            })
            .collect()
    }

    fn set_list(&self, orig: &Row, cur: &Row) -> String {
        let d = self.dialect();
        (0..self.columns.len()).filter(|&i| orig[i] != cur[i]).map(|i| format!("{} = {}", d.quote_ident(&self.columns[i]), d.literal(&cur[i]))).collect::<Vec<_>>().join(", ")
    }

    /// INSERT of the non-NULL cells of a new row.
    fn insert_for(&self, cur: &Row) -> String {
        let idx: Vec<usize> = (0..self.columns.len()).filter(|&i| cur[i].is_some()).collect();
        if idx.is_empty() {
            return self.dialect().insert_defaults(&self.table);
        }
        let cols: Vec<String> = idx.iter().map(|&i| self.columns[i].clone()).collect();
        let vals: Vec<Cell> = idx.iter().map(|&i| cur[i].clone()).collect();
        insert_row(self.dialect(), &self.table, &cols, &vals)
    }

    /// The row as an INSERT statement, for "Copy as INSERT Statement".
    pub fn insert_sql(&self, r: usize) -> String {
        format!("{};", insert_row(self.dialect(), &self.table, &self.columns, &self.rows[r].cur))
    }

    pub fn add_row(&mut self) {
        self.commit_edit();
        self.rows.push(RowState { orig: None, cur: vec![None; self.columns.len()], deleted: false });
        let r = self.rows.len() - 1;
        self.select_cell(r, 0);
        self.take_keys = true;
        self.scroll_to = Some(r);
    }

    /// Deletes a new row outright; marks (or with `toggle`, unmarks) a loaded one.
    pub fn delete_row(&mut self, r: usize, toggle: bool) {
        if self.rows[r].orig.is_none() {
            self.rows.remove(r);
            self.sel = None;
        } else {
            self.rows[r].deleted = !(toggle && self.rows[r].deleted);
        }
    }

    pub fn discard_changes(&mut self) {
        self.editing = None;
        self.notice = None;
        self.find.invalidate();
        self.rows.retain(|r| r.orig.is_some());
        for r in &mut self.rows {
            r.deleted = false;
            if let Some(o) = &r.orig {
                r.cur = o.clone();
            }
        }
    }

    /// Clicking a header cycles ascending → descending → unsorted.
    pub fn toggle_order(&mut self, c: usize) {
        let col = self.columns[c].clone();
        self.order = match &self.order {
            Some((oc, false)) if *oc == col => Some((col, true)),
            Some((oc, true)) if *oc == col => None,
            _ => Some((col, false)),
        };
    }

    pub fn total_rows(&self) -> u64 {
        self.total.unwrap_or(self.rows.len() as u64)
    }

    /// (current page, page count), both from 1.
    pub fn pages(&self) -> (usize, usize) {
        let pages = (self.total_rows() as usize).max(1).div_ceil(self.limit);
        (self.offset / self.limit + 1, pages)
    }

    /// Moves to page `n` (from 1), kept within the pages there are; the caller reloads.
    pub fn go_to_page(&mut self, n: usize) {
        let (_, pages) = self.pages();
        self.offset = (n.clamp(1, pages) - 1) * self.limit;
    }

    /// Shows `n` rows a page from the first page; the caller reloads.
    pub fn set_page_size(&mut self, n: usize) {
        self.limit = n.max(1);
        self.offset = 0;
    }

    /// `Record 3 of 116 in page 1`, `3 records selected in page 1`, `6 cells selected in
    /// page 1`, or the page's row count when no row is selected.
    pub fn record_text(&self) -> String {
        let (page, _) = self.pages();
        if let Some(p) = self.picked_rows().filter(|p| p.end() > p.start()) {
            return format!("{} records selected in page {}", p.end() - p.start() + 1, page);
        }
        if let Some(b) = self.cell_range().filter(|b| self.row_pick.is_none() && b.count() > 1) {
            return format!("{} cells selected in page {}", b.count(), page);
        }
        match self.sel {
            Some((r, _)) => format!("Record {} of {} in page {}", self.offset + r + 1, self.total_rows(), page),
            None => format!("{} records in page {}", self.rows.len(), page),
        }
    }

    /// `Last Refresh: Now`, then how long ago.
    pub fn refresh_text(&self) -> String {
        format!("Last Refresh: {}", ago(self.refreshed.map(|t| t.elapsed())))
    }
}

/// `Now` under a minute, then minutes, then hours; `-` before the first load.
pub(super) fn ago(d: Option<Duration>) -> String {
    match d.map(|d| d.as_secs()) {
        None => "-".to_string(),
        Some(s) if s < 60 => "Now".to_string(),
        Some(s) if s < 3600 => format!("{} min ago", s / 60),
        Some(s) => format!("{} h ago", s / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::ago;
    use std::time::Duration;

    #[test]
    fn refresh_age() {
        let secs = |s| ago(Some(Duration::from_secs(s)));
        assert_eq!((ago(None), secs(59), secs(125), secs(7300)), ("-".into(), "Now".into(), "2 min ago".into(), "2 h ago".into()));
    }
}