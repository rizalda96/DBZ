//! Changing cells in the data grid: one cell through its editor, or many at once (a
//! fill, a paste, Delete). Only values a column can hold get in. No egui here.

use super::cell_pick::CellPos;
use super::form_fields::FieldKind;
use super::{tsv, DataTab};
use crate::domain::Cell;

/// A cell being edited in place.
pub struct CellEdit {
    pub row: usize,
    pub col: usize,
    pub text: String,
    /// The cell was NULL: left empty it stays NULL.
    pub null: bool,
    /// The editor still has to get the keyboard.
    pub focus: bool,
    /// Opened by "Fill Selection": confirmed while empty it still fills.
    pub fill: bool,
    /// Something was typed or picked; otherwise closing the editor changes nothing.
    pub touched: bool,
}

impl CellEdit {
    /// A value the user picked or typed.
    pub fn set(&mut self, value: Cell) {
        self.null = value.is_none();
        self.text = value.unwrap_or_default();
        self.touched = true;
    }
}

/// What a column takes, looked up once for a whole fill.
struct ColumnRule {
    kind: FieldKind,
    not_null: bool,
    key: bool,
}

/// How many cells a fill changed and how many it left alone.
#[derive(Default)]
struct Tally {
    done: usize,
    skipped: usize,
}

impl Tally {
    fn add(&mut self, stored: bool) {
        if stored {
            self.done += 1;
        } else {
            self.skipped += 1;
        }
    }
}

impl DataTab {
    fn rule(&self, c: usize) -> ColumnRule {
        let def = self.columns.get(c).and_then(|name| self.fields.iter().find(|f| &f.name == name));
        ColumnRule { kind: FieldKind::of(self.kind, def), not_null: def.is_some_and(|f| f.not_null), key: def.is_some_and(|f| f.key) }
    }

    pub fn column_kind(&self, c: usize) -> FieldKind {
        self.rule(c).kind
    }

    /// Whether the cell may be NULL; a new record may leave any column to its default.
    pub fn may_be_null(&self, (r, c): CellPos) -> bool {
        !self.rule(c).not_null || self.rows.get(r).is_some_and(|row| row.orig.is_none())
    }

    /// Opens the editor on a cell with its value.
    pub fn start_edit(&mut self, r: usize, c: usize) {
        let Some(cell) = self.rows.get(r).and_then(|row| row.cur.get(c)) else { return };
        let text = cell.clone().unwrap_or_default();
        self.open_editor((r, c), text, false);
    }

    /// Typing on a selected cell: opens the editor with what was typed instead of the value.
    pub fn type_over(&mut self, (r, c): CellPos, typed: &str) {
        if self.column_kind(c).accepts(typed) {
            self.open_editor((r, c), typed.to_string(), false);
            if let Some(e) = &mut self.editing {
                e.touched = true;
            }
        }
    }

    /// "Fill Selection": an empty editor whose value goes to every selected cell.
    pub fn start_fill(&mut self, r: usize, c: usize) {
        self.open_editor((r, c), String::new(), true);
    }

    fn open_editor(&mut self, (r, c): CellPos, text: String, fill: bool) {
        self.notice = None;
        if self.column_kind(c) == FieldKind::ReadOnly {
            self.notice = Some(format!("{} is set by the server and can't be edited", self.columns[c]));
            return;
        }
        let Some(row) = self.rows.get(r).filter(|row| !row.deleted) else { return };
        let null = !fill && row.cur[c].is_none();
        self.editing = Some(CellEdit { row: r, col: c, text, null, focus: true, fill, touched: false });
        self.scroll_to_cell((r, c));
    }

    /// The value in the editor; None when its column can't hold it (or nothing is edited).
    pub fn edit_value(&self) -> Option<Cell> {
        let e = self.editing.as_ref()?;
        let cell = self.rows.get(e.row)?.cur.get(e.col)?;
        if e.null && e.text.is_empty() {
            return Some(None);
        }
        // Unchanged is always fine, even a value typed text couldn't be (0000-00-00).
        if !e.fill && cell.as_deref() == Some(e.text.as_str()) {
            return Some(cell.clone());
        }
        let value = self.column_kind(e.col).read(self.kind, &e.text)?;
        (value.is_some() || self.may_be_null((e.row, e.col))).then_some(value)
    }

    /// Closes the editor and stores its value: in every selected cell when there are
    /// several, so Enter, Ctrl+S and a click elsewhere all mean the whole block. A value
    /// the column can't hold is dropped with a notice; returns false then.
    pub fn commit_edit(&mut self) -> bool {
        let value = self.edit_value();
        let Some(e) = self.editing.take().filter(|e| e.touched) else { return true };
        let Some(value) = value else {
            let column = self.columns.get(e.col).map_or("", |c| c.as_str());
            self.notice = Some(format!("\"{}\" isn't a value {} can hold, so the cell keeps its old one", e.text, column));
            return false;
        };
        if self.many_cells() {
            self.fill(&value);
            return true;
        }
        let Some(cell) = self.rows.get_mut(e.row).and_then(|row| row.cur.get_mut(e.col)) else { return true };
        if *cell != value {
            *cell = value;
            self.find.invalidate();
        }
        true
    }

    /// Ctrl+Enter: the editor's value goes to every selected cell, also when it is the one
    /// the cell already had. Returns false, with the editor still open, when its column
    /// can't hold it.
    pub fn commit_fill(&mut self) -> bool {
        let Some(value) = self.edit_value() else { return false };
        self.editing = None;
        self.fill(&value);
        true
    }

    /// Puts `value` in every selected cell that can hold it. Key columns are left alone
    /// when several rows are selected: the same key twice would fail to save.
    pub fn fill(&mut self, value: &Cell) {
        let Some(range) = self.cell_range() else { return };
        let many_rows = range.rows.end() > range.rows.start();
        let mut tally = Tally::default();
        for c in range.cols {
            let rule = self.rule(c);
            let new = if many_rows && rule.key { None } else { self.fit(&rule, value) };
            for r in range.rows.clone() {
                tally.add(self.store((r, c), &rule, new.as_ref()));
            }
        }
        self.report("Filled", &tally);
    }

    /// Delete: NULL in every selected cell. Rows picked in the gutter are left alone:
    /// there Delete could as well mean the records.
    pub fn clear_cells(&mut self) {
        if self.row_pick.is_none() {
            self.fill(&None);
        }
    }

    /// Ctrl+V: cells copied from a spreadsheet (or here) go in from the top left selected
    /// cell on; a single value fills the whole selection. What falls outside the page is
    /// skipped.
    pub fn paste(&mut self, text: &str) {
        let cells = tsv::parse(text);
        if cells.len() == 1 && cells[0].len() == 1 {
            return self.fill(&Some(cells[0][0].clone()));
        }
        let Some(range) = self.cell_range() else { return };
        // Whole rows picked: the pasted cells are whole rows too.
        let (top, left) = (*range.rows.start(), if self.row_pick.is_some() { 0 } else { *range.cols.start() });
        let width = cells.iter().map(Vec::len).max().unwrap_or(0);
        let mut tally = Tally::default();
        for i in 0..width {
            let rule = self.rule(left + i);
            for (j, value) in cells.iter().enumerate().filter_map(|(j, row)| Some((j, row.get(i)?))) {
                let at = (top + j, left + i);
                let new = self.fit(&rule, &Some(value.clone()));
                tally.add(self.stays_null(at, value) || self.store(at, &rule, new.as_ref()));
            }
        }
        self.select_cell(top, left);
        self.extend_to((top + cells.len() - 1).min(self.rows.len() - 1), (left + width - 1).min(self.columns.len() - 1));
        self.report("Pasted", &tally);
    }

    /// A NULL is copied as an empty cell; pasted over a NULL it leaves it NULL.
    fn stays_null(&self, (r, c): CellPos, pasted: &str) -> bool {
        pasted.is_empty() && self.rows.get(r).and_then(|row| row.cur.get(c)).is_some_and(|cell| cell.is_none())
    }

    /// `value` as the column stores it; None when it can't.
    fn fit(&self, rule: &ColumnRule, value: &Cell) -> Option<Cell> {
        match value {
            Some(text) => rule.kind.read(self.kind, text),
            None => (rule.kind != FieldKind::ReadOnly).then_some(None),
        }
    }

    /// Stores `new` in a cell, unless the cell can't take it.
    fn store(&mut self, (r, c): CellPos, rule: &ColumnRule, new: Option<&Cell>) -> bool {
        let Some(new) = new else { return false };
        let Some(row) = self.rows.get_mut(r).filter(|row| !row.deleted) else { return false };
        if new.is_none() && rule.not_null && row.orig.is_some() {
            return false;
        }
        let Some(cell) = row.cur.get_mut(c) else { return false };
        *cell = new.clone();
        true
    }

    fn report(&mut self, what: &str, tally: &Tally) {
        self.find.invalidate();
        let cells = |n: usize| format!("{} cell{}", n, if n == 1 { "" } else { "s" });
        self.notice = match (tally.done, tally.skipped) {
            (0 | 1, 0) => None,
            (done, 0) => Some(format!("{} {}", what, cells(done))),
            (done, skipped) => Some(format!("{} {}, skipped {}: a key, NOT NULL or read-only column, or a value of another type", what, cells(done), skipped)),
        };
    }

    /// What Ctrl+C copies: the picked rows, the block, or the selected cell as it is.
    pub fn selection_text(&self) -> Option<String> {
        if self.row_pick.is_some() {
            return Some(self.rows_text(&self.target_rows()));
        }
        let range = self.cell_range()?;
        if range.count() == 1 {
            let cell = self.rows.get(*range.rows.start())?.cur.get(*range.cols.start())?;
            return Some(cell.clone().unwrap_or_default());
        }
        Some(self.rows[range.rows].iter().map(|row| tsv::line(row.cur[range.cols.clone()].iter())).collect::<Vec<_>>().join("\n"))
    }

    /// Where the value goes while several cells are selected and one is being edited.
    pub fn edit_hint(&self) -> Option<String> {
        self.editing.as_ref()?;
        let n = self.cell_range()?.count();
        (n > 1).then(|| format!("The value goes to all {} selected cells, Esc cancels", n))
    }
}

#[cfg(test)]
#[path = "cell_edit_tests.rs"]
mod tests;
