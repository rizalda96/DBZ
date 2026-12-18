//! The block of cells selected in the data grid: a drag, Shift+click or Shift+arrow
//! stretches it from where it started, Ctrl+A takes the page. No egui here.

use std::ops::RangeInclusive;

use super::DataTab;

/// A cell by (row, column).
pub type CellPos = (usize, usize);

/// A rectangle of cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRange {
    pub rows: RangeInclusive<usize>,
    pub cols: RangeInclusive<usize>,
}

impl CellRange {
    fn height(&self) -> usize {
        self.rows.end() - self.rows.start() + 1
    }

    fn width(&self) -> usize {
        self.cols.end() - self.cols.start() + 1
    }

    /// How many cells.
    pub fn count(&self) -> usize {
        self.height() * self.width()
    }

    pub fn contains(&self, (r, c): CellPos) -> bool {
        self.rows.contains(&r) && self.cols.contains(&c)
    }
}

/// Which cells besides the active one were selected.
#[derive(Clone, Copy, Debug, Default)]
pub struct Selection {
    block: Option<(CellPos, CellPos)>,
    rows: Option<(usize, usize)>,
}

/// A step in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl DataTab {
    /// Selects one cell and nothing else.
    pub fn select_cell(&mut self, r: usize, c: usize) {
        self.sel = Some((r, c));
        self.block = None;
        self.row_pick = None;
    }

    /// The primary button went down on a cell; with `extend` (Shift) the block runs to
    /// it. The edit in progress is kept.
    pub fn press_cell(&mut self, r: usize, c: usize, extend: bool) {
        // After an edit the notice is about that edit, so it stays.
        if self.editing.is_none() {
            self.notice = None;
        }
        self.commit_edit();
        self.before_press = [self.before_press[1], Selection { block: self.block, rows: self.row_pick }];
        if extend && self.sel.is_some() {
            self.extend_to(r, c);
        } else {
            self.select_cell(r, c);
        }
        self.dragging = true;
        self.take_keys = true;
    }

    /// A double-click edits the cell. Its first press reduced a selection around the cell
    /// to that cell, so bring the selection back: the edit is for all of it.
    pub fn edit_clicked(&mut self, r: usize, c: usize) {
        self.select_cell(r, c);
        (self.block, self.row_pick) = (self.before_press[0].block, self.before_press[0].rows);
        if !self.cell_range().is_some_and(|b| b.contains((r, c))) {
            self.select_cell(r, c);
        }
        self.start_edit(r, c);
    }

    /// Stretches the block from where it started (or the selected cell) to (`r`, `c`).
    pub fn extend_to(&mut self, r: usize, c: usize) {
        let Some(start) = self.block.map(|(a, _)| a).or(self.sel) else { return };
        self.row_pick = None;
        self.block = (start != (r, c)).then_some((start, (r, c)));
    }

    /// Ctrl+A: every cell of the page.
    pub fn select_all_cells(&mut self) {
        let (Some(r), Some(c)) = (self.rows.len().checked_sub(1), self.columns.len().checked_sub(1)) else { return };
        self.row_pick = None;
        self.sel = Some((0, 0));
        self.block = Some(((0, 0), (r, c)));
    }

    /// An arrow key: moves the selected cell, or with `extend` the block's far corner.
    pub fn move_sel(&mut self, dir: Dir, extend: bool) {
        let Some(sel) = self.sel else { return };
        let (r, c) = self.block.filter(|_| extend).map_or(sel, |(_, end)| end);
        let (last_row, last_col) = (self.rows.len().saturating_sub(1), self.columns.len().saturating_sub(1));
        let to = match dir {
            Dir::Up => (r.saturating_sub(1), c),
            Dir::Down => ((r + 1).min(last_row), c),
            Dir::Left => (r, c.saturating_sub(1)),
            Dir::Right => (r, (c + 1).min(last_col)),
        };
        if extend {
            self.extend_to(to.0, to.1);
        } else {
            self.select_cell(to.0, to.1);
        }
        self.scroll_to_cell(to);
    }

    /// Scrolls to a cell on the next frame.
    pub(super) fn scroll_to_cell(&mut self, at: CellPos) {
        self.scroll_to = Some(at.0);
        self.show_cell = Some(at);
    }

    /// What a fill, paste or Delete acts on: the block, the selected column of the rows
    /// picked in the gutter, or the selected cell.
    pub fn cell_range(&self) -> Option<CellRange> {
        let (last_row, last_col) = (self.rows.len().checked_sub(1)?, self.columns.len().checked_sub(1)?);
        let sel = self.sel?;
        let (a, b) = match (self.row_pick, self.block) {
            (Some((first, last)), _) => ((first, sel.1), (last, sel.1)),
            (None, block) => block.unwrap_or((sel, sel)),
        };
        let span = |x: usize, y: usize, last: usize| x.min(y).min(last)..=x.max(y).min(last);
        Some(CellRange { rows: span(a.0, b.0, last_row), cols: span(a.1, b.1, last_col) })
    }

    /// Whether more than one cell would be filled.
    pub fn many_cells(&self) -> bool {
        self.cell_range().is_some_and(|r| r.count() > 1)
    }

    /// Whether the cell is drawn as selected.
    pub fn cell_selected(&self, r: usize, c: usize) -> bool {
        self.sel == Some((r, c)) || self.row_picked(r) || (self.block.is_some() && self.cell_range().is_some_and(|b| b.contains((r, c))))
    }
}

#[cfg(test)]
mod tests {
    use super::{CellRange, Dir};
    use crate::domain::DbKind;
    use crate::ui::views::data::{DataTab, RowState};

    fn tab() -> DataTab {
        let mut t = DataTab::new(1, 1, DbKind::MySql, "shop".into(), "t".into());
        t.columns = vec!["a".into(), "b".into(), "c".into()];
        t.rows = (0..5).map(|_| RowState::loaded(vec![None, None, None])).collect();
        t
    }

    fn range(t: &DataTab) -> CellRange {
        t.cell_range().expect("a selection")
    }

    #[test]
    fn a_block_runs_from_its_start_in_any_direction() {
        let mut t = tab();
        assert_eq!(t.cell_range(), None);
        t.press_cell(3, 2, false);
        assert_eq!((range(&t).count(), t.many_cells()), (1, false));
        t.extend_to(1, 1);
        assert_eq!(range(&t), CellRange { rows: 1..=3, cols: 1..=2 });
        assert_eq!(t.sel, Some((3, 2)), "the cell typed into stays where the block started");
        assert!(t.cell_selected(2, 1) && !t.cell_selected(2, 0));
        t.press_cell(4, 2, true);
        assert_eq!(range(&t), CellRange { rows: 3..=4, cols: 2..=2 });
        t.press_cell(0, 0, false);
        assert_eq!(range(&t).count(), 1);
        t.select_all_cells();
        assert_eq!(range(&t).count(), 15);
    }

    #[test]
    fn arrows_move_and_shift_arrows_stretch() {
        let mut t = tab();
        t.select_cell(0, 0);
        t.move_sel(Dir::Up, false);
        t.move_sel(Dir::Down, true);
        t.move_sel(Dir::Right, true);
        assert_eq!((range(&t), t.sel), (CellRange { rows: 0..=1, cols: 0..=1 }, Some((0, 0))));
        t.move_sel(Dir::Down, false);
        assert_eq!((t.sel, t.block, t.scroll_to), (Some((1, 0)), None, Some(1)));
    }

    #[test]
    fn a_double_click_keeps_the_selection_it_is_inside_of() {
        let mut t = tab();
        let double_click = |t: &mut DataTab, r: usize, c: usize| {
            t.press_cell(r, c, false);
            t.press_cell(r, c, false);
            t.edit_clicked(r, c);
        };
        t.select_cell(0, 1);
        t.extend_to(2, 1);
        double_click(&mut t, 1, 1);
        assert_eq!((range(&t), t.sel), (CellRange { rows: 0..=2, cols: 1..=1 }, Some((1, 1))));
        double_click(&mut t, 4, 1);
        assert_eq!(range(&t).count(), 1, "outside of it");
        t.pick_rows(1, false);
        t.pick_rows(3, true);
        double_click(&mut t, 2, 2);
        assert_eq!(range(&t), CellRange { rows: 1..=3, cols: 2..=2 });
        // A single click lets go of it, also for a later double-click.
        t.press_cell(2, 2, false);
        double_click(&mut t, 2, 2);
        assert_eq!(range(&t).count(), 1);
    }

    #[test]
    fn rows_picked_in_the_gutter_mean_their_selected_column() {
        let mut t = tab();
        t.select_cell(1, 2);
        t.pick_rows(3, true);
        assert_eq!(range(&t), CellRange { rows: 1..=3, cols: 2..=2 });
    }
}
