//! Whole rows picked in the grid's gutter: a click picks one, Shift+click or a drag
//! picks the rows from the first one to here. Delete and Copy then act on all of them.

use std::ops::RangeInclusive;

use super::{tsv, DataTab};

impl DataTab {
    /// The picked rows, first to last.
    pub fn picked_rows(&self) -> Option<RangeInclusive<usize>> {
        self.row_pick.map(|(a, b)| a.min(b)..=a.max(b))
    }

    pub fn row_picked(&self, r: usize) -> bool {
        self.picked_rows().is_some_and(|p| p.contains(&r))
    }

    /// A gutter click on row `r`; with `extend` (Shift, or a drag) the pick runs from
    /// where it started (or the selected cell's row) to `r`.
    pub fn pick_rows(&mut self, r: usize, extend: bool) {
        self.commit_edit();
        let anchor = match (self.row_pick, self.sel) {
            (Some((a, _)), _) if extend => a,
            (None, Some((sr, _))) if extend => sr,
            _ => r,
        };
        self.block = None;
        self.row_pick = Some((anchor, r));
        self.take_keys = true;
        let col = self.sel.map_or(0, |(_, c)| c);
        self.sel = Some((r, col));
    }

    /// The gutter's header corner: every row of the page.
    pub fn pick_all_rows(&mut self) {
        let Some(last) = self.rows.len().checked_sub(1) else { return };
        self.commit_edit();
        self.block = None;
        self.row_pick = Some((0, last));
        self.take_keys = true;
        self.sel = Some((0, self.sel.map_or(0, |(_, c)| c)));
    }

    /// What Delete Record acts on: the picked rows, else the rows of the selected cells.
    pub fn target_rows(&self) -> Vec<usize> {
        self.picked_rows().or_else(|| self.cell_range().map(|b| b.rows)).map_or_else(Vec::new, |rows| rows.collect())
    }

    /// [`DataTab::delete_row`] for each of `rows`, last first so new rows going away
    /// don't move the ones before them.
    pub fn delete_rows(&mut self, rows: &[usize], toggle: bool) {
        let mut sorted: Vec<usize> = rows.iter().copied().filter(|r| *r < self.rows.len()).collect();
        sorted.sort_unstable();
        for r in sorted.into_iter().rev() {
            self.delete_row(r, toggle);
        }
        self.row_pick = None;
        self.block = None;
        if self.sel.is_some_and(|(r, _)| r >= self.rows.len()) {
            self.sel = None;
        }
    }

    /// The rows as tab-separated lines (NULL as empty), for the clipboard.
    pub fn rows_text(&self, rows: &[usize]) -> String {
        let line = |r: &usize| tsv::line(self.rows[*r].cur.iter());
        rows.iter().filter(|r| **r < self.rows.len()).map(line).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::DbKind;
    use crate::ui::views::data::{DataTab, RowState};

    fn tab() -> DataTab {
        let mut t = DataTab::new(1, 1, DbKind::MySql, "shop".into(), "t".into());
        t.columns = vec!["id".into(), "name".into()];
        t.rows = (0..5).map(|i| RowState::loaded(vec![Some(i.to_string()), None])).collect();
        t
    }

    #[test]
    fn click_shift_and_drag_pick_ranges() {
        let mut t = tab();
        t.sel = Some((1, 1));
        t.pick_rows(3, true);
        assert_eq!((t.picked_rows(), t.sel), (Some(1..=3), Some((3, 1))));
        t.pick_rows(0, true);
        assert_eq!(t.picked_rows(), Some(0..=1));
        t.pick_rows(4, false);
        assert_eq!(t.target_rows(), [4]);
        t.pick_all_rows();
        assert_eq!(t.picked_rows(), Some(0..=4));
        assert_eq!(t.rows_text(&[0, 2]), "0\t\n2\t");
    }

    #[test]
    fn deleting_picked_rows_removes_new_ones_and_marks_loaded_ones() {
        let mut t = tab();
        t.add_row();
        t.add_row();
        t.row_pick = Some((6, 3));
        t.delete_rows(&t.target_rows(), false);
        assert_eq!(t.rows.len(), 5);
        assert!(t.rows[3].deleted && t.rows[4].deleted && !t.rows[2].deleted);
        assert_eq!((t.row_pick, t.sel), (None, None));
    }
}
