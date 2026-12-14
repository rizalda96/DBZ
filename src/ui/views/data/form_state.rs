//! The form view of a data tab: one record at a time, each field on its own line. The
//! record shown is the selected cell's row. No egui here.

use super::DataTab;

/// A move from the form's record buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordMove {
    First,
    Prev,
    Next,
    Last,
}

impl DataTab {
    /// The row the form shows: the selected one, else the first; None with no rows.
    pub fn form_row(&self) -> Option<usize> {
        let last = self.rows.len().checked_sub(1)?;
        Some(self.sel.map_or(0, |(r, _)| r.min(last)))
    }

    /// Switches between the grid and the form; an edit in progress is kept.
    pub fn set_form(&mut self, on: bool) {
        self.commit_edit();
        self.form = on;
        self.row_pick = None;
        if let (true, None, Some(r)) = (on, self.sel, self.form_row()) {
            self.sel = Some((r, 0));
        }
    }

    /// Moves the form to another record. Past the first or last row of the page it goes
    /// to the page before or after; returns true when that page has to be loaded.
    pub fn step_record(&mut self, m: RecordMove) -> bool {
        let Some(r) = self.form_row() else { return false };
        let col = self.sel.map_or(0, |(_, c)| c);
        let last = self.rows.len() - 1;
        let (page, pages) = self.pages();
        let (to, turn) = match m {
            RecordMove::First => (0, None),
            RecordMove::Last => (last, None),
            RecordMove::Prev if r == 0 && page > 1 => (self.limit - 1, Some(page - 1)),
            RecordMove::Next if r == last && page < pages => (0, Some(page + 1)),
            RecordMove::Prev => (r.saturating_sub(1), None),
            RecordMove::Next => ((r + 1).min(last), None),
        };
        self.commit_edit();
        self.sel = Some((to, col));
        self.row_pick = None;
        if let Some(p) = turn {
            self.go_to_page(p);
        }
        turn.is_some()
    }

    /// Whether the record buttons can move that way.
    pub fn can_step(&self, m: RecordMove) -> bool {
        let Some(r) = self.form_row() else { return false };
        let (page, pages) = self.pages();
        match m {
            RecordMove::First => r > 0,
            RecordMove::Last => r + 1 < self.rows.len(),
            RecordMove::Prev => r > 0 || page > 1,
            RecordMove::Next => r + 1 < self.rows.len() || page < pages,
        }
    }

    /// A field typed into in the form. A NULL left empty stays NULL.
    pub fn set_field(&mut self, r: usize, c: usize, text: String) {
        let Some(cell) = self.rows.get_mut(r).and_then(|row| row.cur.get_mut(c)) else { return };
        if cell.as_deref() == Some(text.as_str()) || (cell.is_none() && text.is_empty()) {
            return;
        }
        *cell = Some(text);
        self.find.invalidate();
    }

    /// The form's "Set to NULL".
    pub fn set_null(&mut self, r: usize, c: usize) {
        if let Some(cell) = self.rows.get_mut(r).and_then(|row| row.cur.get_mut(c)) {
            *cell = None;
            self.find.invalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RecordMove;
    use crate::domain::DbKind;
    use crate::ui::views::data::{DataTab, RowState};

    fn tab(rows: usize, total: u64, limit: usize) -> DataTab {
        let mut t = DataTab::new(1, 1, DbKind::MySql, "db".into(), "t".into());
        t.columns = vec!["id".into(), "name".into()];
        t.rows = (0..rows).map(|i| RowState::loaded(vec![Some(i.to_string()), None])).collect();
        t.total = Some(total);
        t.limit = limit;
        t
    }

    #[test]
    fn the_form_shows_the_selected_record_and_steps_through_the_page() {
        let mut t = tab(3, 3, 1000);
        t.set_form(true);
        assert_eq!((t.form, t.form_row()), (true, Some(0)));
        assert!(!t.can_step(RecordMove::Prev) && t.can_step(RecordMove::Next));
        assert!(!t.step_record(RecordMove::Next));
        assert_eq!(t.form_row(), Some(1));
        t.step_record(RecordMove::Last);
        assert_eq!(t.form_row(), Some(2));
        assert!(!t.can_step(RecordMove::Next) && !t.step_record(RecordMove::Next));
        t.step_record(RecordMove::First);
        assert_eq!(t.form_row(), Some(0));
        assert_eq!(tab(0, 0, 1000).form_row(), None);
    }

    #[test]
    fn stepping_past_the_page_turns_it() {
        let mut t = tab(2, 5, 2);
        t.sel = Some((1, 1));
        assert!(t.can_step(RecordMove::Next));
        assert!(t.step_record(RecordMove::Next));
        assert_eq!((t.offset, t.sel), (2, Some((0, 1))));
        assert!(t.step_record(RecordMove::Prev));
        assert_eq!((t.offset, t.sel), (0, Some((1, 1))));
    }

    #[test]
    fn typing_in_a_field_edits_the_row_and_null_stays_null() {
        let mut t = tab(1, 1, 1000);
        t.set_field(0, 1, String::new());
        assert!(!t.dirty());
        t.set_field(0, 1, "Ann".into());
        assert_eq!(t.rows[0].cur[1].as_deref(), Some("Ann"));
        assert!(t.dirty());
        t.set_null(0, 1);
        assert!(!t.dirty());
    }
}
