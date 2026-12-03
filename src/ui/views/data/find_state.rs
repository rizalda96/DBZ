//! Ctrl+F in a data tab: finds text in the cells of the loaded page and steps through
//! the matches. Case-insensitive; NULL cells never match. No egui here.

use std::time::Instant;

use super::DataTab;

/// A cell by (row, column).
type Pos = (usize, usize);

#[derive(Default)]
pub struct FindState {
    /// The find bar shows (and matches are highlighted).
    pub open: bool,
    pub text: String,
    /// Scroll the selected match into view sideways once it is drawn.
    pub reveal: bool,
    /// Every matching cell of the page, row by row.
    hits: Vec<Pos>,
    /// What `hits` was found for: the text, row count and load time; None after an edit.
    found_for: Option<(String, usize, Option<Instant>)>,
}

impl FindState {
    pub fn close(&mut self) {
        self.open = false;
        self.reveal = false;
    }

    /// The cell values changed; find again on the next frame.
    pub fn invalidate(&mut self) {
        self.found_for = None;
    }

    pub fn has_hits(&self) -> bool {
        !self.hits.is_empty()
    }
}

impl DataTab {
    /// Finds the matches again when the text, the rows or their values changed.
    pub fn refresh_find(&mut self) {
        let key = (self.find.text.clone(), self.rows.len(), self.refreshed);
        if self.find.found_for.as_ref() == Some(&key) {
            return;
        }
        let needle = self.find.text.to_lowercase();
        self.find.hits = if needle.is_empty() { vec![] } else { self.cells_with(&needle) };
        self.find.found_for = Some(key);
    }

    fn cells_with(&self, needle: &str) -> Vec<Pos> {
        let matches = |v: &Option<String>| v.as_deref().is_some_and(|v| v.to_lowercase().contains(needle));
        self.rows.iter().enumerate().flat_map(|(r, row)| row.cur.iter().enumerate().filter(|(_, v)| matches(v)).map(move |(c, _)| (r, c))).collect()
    }

    /// After the text changed: selects the first match from the selected cell on.
    pub fn find_first(&mut self) {
        self.refresh_find();
        if let Some(hit) = next_hit(&self.find.hits, self.sel, false, true) {
            self.go_to_hit(hit);
        }
    }

    /// Selects the match after the selected cell (`back`: before it), wrapping around.
    pub fn find_step(&mut self, back: bool) {
        self.refresh_find();
        if let Some(hit) = next_hit(&self.find.hits, self.sel, back, false) {
            self.go_to_hit(hit);
        }
    }

    fn go_to_hit(&mut self, (r, c): Pos) {
        self.commit_edit();
        self.sel = Some((r, c));
        self.row_pick = None;
        self.scroll_to = Some(r);
        self.find.reveal = true;
    }

    /// Whether cell (`r`, `c`) is highlighted as a match.
    pub fn find_hit(&self, r: usize, c: usize) -> bool {
        self.find.open && self.find.hits.binary_search(&(r, c)).is_ok()
    }

    /// `3 of 12` while a match is selected, `12 matches` otherwise, `No matches`.
    pub fn find_status(&self) -> String {
        let n = self.find.hits.len();
        match self.sel.and_then(|s| self.find.hits.binary_search(&s).ok()) {
            _ if self.find.text.is_empty() => String::new(),
            _ if n == 0 => "No matches".to_string(),
            Some(i) => format!("{} of {}", i + 1, n),
            None => format!("{} match{}", n, if n == 1 { "" } else { "es" }),
        }
    }
}

/// The first hit after `from` (`back`: before it), or `from` itself when `inclusive`;
/// wraps to the other end. `hits` is in row-major order.
fn next_hit(hits: &[Pos], from: Option<Pos>, back: bool, inclusive: bool) -> Option<Pos> {
    let Some(f) = from else { return if back { hits.last() } else { hits.first() }.copied() };
    let found = if back { hits.iter().rev().find(|&&h| h < f || (inclusive && h == f)) } else { hits.iter().find(|&&h| h > f || (inclusive && h == f)) };
    found.or(if back { hits.last() } else { hits.first() }).copied()
}

#[cfg(test)]
mod tests {
    use super::super::{DataTab, RowState};
    use crate::domain::DbKind;

    fn tab(rows: &[[Option<&str>; 2]]) -> DataTab {
        let mut t = DataTab::new(1, 1, DbKind::MySql, "db".into(), "t".into());
        t.columns = vec!["a".into(), "b".into()];
        t.rows = rows.iter().map(|r| RowState::loaded(r.iter().map(|v| v.map(str::to_string)).collect())).collect();
        t.find.open = true;
        t
    }

    #[test]
    fn finds_cells_ignoring_case_and_null() {
        let mut t = tab(&[[Some("Alice"), None], [Some("bob"), Some("ALI")], [None, Some("x")]]);
        t.find.text = "ali".into();
        t.find_first();
        assert_eq!(t.sel, Some((0, 0)));
        assert!(t.find_hit(1, 1) && !t.find_hit(1, 0) && !t.find_hit(0, 1));
        assert_eq!(t.find_status(), "1 of 2");
    }

    #[test]
    fn steps_through_matches_and_wraps() {
        let mut t = tab(&[[Some("ab"), Some("b")], [Some("c"), Some("abc")]]);
        t.find.text = "b".into();
        t.find_first();
        let mut seen = vec![t.sel];
        for _ in 0..3 {
            t.find_step(false);
            seen.push(t.sel);
        }
        assert_eq!(seen, [Some((0, 0)), Some((0, 1)), Some((1, 1)), Some((0, 0))]);
        t.find_step(true);
        assert_eq!(t.sel, Some((1, 1)));
    }

    #[test]
    fn starts_from_the_selected_cell_and_follows_edits() {
        let mut t = tab(&[[Some("x"), Some("y")], [Some("x"), Some("y")]]);
        t.sel = Some((0, 1));
        t.find.text = "x".into();
        t.find_first();
        assert_eq!(t.sel, Some((1, 0)));
        t.start_edit(1, 0);
        t.editing.as_mut().unwrap().text = "z".into();
        t.commit_edit();
        t.refresh_find();
        assert_eq!(t.find_status(), "1 match");
        t.find.text = "nope".into();
        t.refresh_find();
        assert_eq!(t.find_status(), "No matches");
    }
}
