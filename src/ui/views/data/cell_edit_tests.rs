use crate::domain::{DbKind, FieldDef};
use crate::ui::views::data::{DataTab, RowState};

/// Five records of id (key), name (text, NULL in every record), qty (integer, NOT NULL)
/// and created (timestamp).
fn tab() -> DataTab {
    let mut t = DataTab::new(1, 1, DbKind::PostgreSql, "shop".into(), "t".into());
    let def = |name: &str, ty: &str, key: bool, not_null: bool| FieldDef { name: name.into(), ty: ty.into(), key, not_null, ..Default::default() };
    t.fields = vec![def("id", "integer", true, true), def("name", "text", false, false), def("qty", "integer", false, true), def("created", "timestamp", false, false)];
    t.columns = t.fields.iter().map(|f| f.name.clone()).collect();
    t.rows = (0..5).map(|i| RowState::loaded(vec![Some(i.to_string()), None, Some("1".into()), Some("2025-06-21 11:50:14".into())])).collect();
    t
}

fn column(t: &DataTab, c: usize) -> Vec<Option<&str>> {
    t.rows.iter().map(|r| r.cur[c].as_deref()).collect()
}

/// Selects the cells from `a` to `b`.
fn select(t: &mut DataTab, a: (usize, usize), b: (usize, usize)) {
    t.select_cell(a.0, a.1);
    t.extend_to(b.0, b.1);
}

fn type_text(t: &mut DataTab, text: &str) {
    t.editing.as_mut().expect("an open editor").set(Some(text.into()));
}

#[test]
fn an_edit_in_a_block_goes_to_all_of_it() {
    let mut t = tab();
    select(&mut t, (1, 1), (3, 1));
    t.type_over((1, 1), "x");
    assert_eq!(t.edit_hint().as_deref(), Some("The value goes to all 3 selected cells, Esc cancels"));
    assert!(t.commit_edit());
    assert_eq!(column(&t, 1), [None, Some("x"), Some("x"), Some("x"), None]);
    assert_eq!(t.notice.as_deref(), Some("Filled 3 cells"));
    assert_eq!(t.change_statements().len(), 3);
    // Clicking away keeps it too, and the notice about it.
    t.type_over((1, 1), "y");
    t.press_cell(4, 1, false);
    assert_eq!(column(&t, 1), [None, Some("y"), Some("y"), Some("y"), None]);
    assert_eq!(t.notice.as_deref(), Some("Filled 3 cells"));
}

#[test]
fn looking_into_a_cell_of_a_block_leaves_the_others() {
    let mut t = tab();
    t.rows[1].cur[1] = Some("a".into());
    select(&mut t, (1, 1), (3, 1));
    t.start_edit(1, 1);
    assert!(t.commit_edit());
    assert_eq!(column(&t, 1), [None, Some("a"), None, None, None]);
    // Typed again, or confirmed with Ctrl+Enter, the same value does go to all.
    t.type_over((1, 1), "a");
    assert!(t.commit_edit());
    assert_eq!(column(&t, 1)[1..4], [Some("a"); 3]);
    t.rows[2].cur[1] = None;
    t.start_edit(1, 1);
    assert!(t.commit_fill());
    assert_eq!(column(&t, 1)[1..4], [Some("a"); 3]);
}

#[test]
fn a_fill_skips_what_cant_take_the_value() {
    let mut t = tab();
    t.rows[4].deleted = true;
    t.select_all_cells();
    t.fill(&Some("7".into()));
    assert_eq!(column(&t, 0), [Some("0"), Some("1"), Some("2"), Some("3"), Some("4")], "keys stay");
    assert_eq!(column(&t, 1), [Some("7"), Some("7"), Some("7"), Some("7"), None], "a deleted record stays");
    assert_eq!(column(&t, 2)[..4], [Some("7"); 4]);
    assert_eq!(column(&t, 3)[0], Some("2025-06-21 11:50:14"), "7 is no date");
    assert!(t.notice.as_deref().is_some_and(|n| n.starts_with("Filled 8 cells, skipped 12")), "{:?}", t.notice);
}

#[test]
fn delete_sets_null_where_it_may() {
    let mut t = tab();
    select(&mut t, (0, 2), (1, 3));
    t.clear_cells();
    assert_eq!((column(&t, 2)[0], column(&t, 3)[..2].to_vec()), (Some("1"), vec![None, None]));
    t.pick_rows(3, false);
    t.sel = Some((3, 3));
    t.clear_cells();
    assert!(t.rows[3].cur[3].is_some(), "whole rows are left alone");
    // A new record may leave a NOT NULL column to its default.
    t.add_row();
    t.rows[5].cur[2] = Some("1".into());
    t.select_cell(5, 2);
    t.clear_cells();
    assert_eq!(t.rows[5].cur[2], None);
}

#[test]
fn pasting_from_a_spreadsheet() {
    let mut t = tab();
    t.select_cell(3, 1);
    t.paste("a\t5\nb\tmany\nc\t6\n");
    assert_eq!((column(&t, 1)[3], column(&t, 1)[4]), (Some("a"), Some("b")));
    assert_eq!((column(&t, 2)[3], column(&t, 2)[4]), (Some("5"), Some("1")), "many is no number");
    assert!(t.notice.as_deref().is_some_and(|n| n.starts_with("Pasted 3 cells, skipped 3")), "{:?}", t.notice);
    assert_eq!(t.cell_range().map(|r| (r.rows, r.cols)), Some((3..=4, 1..=2)), "what was pasted is selected");
    // An empty cell in the middle keeps the ones below it in their rows.
    t.select_cell(0, 1);
    t.paste("a\n\nc");
    assert_eq!(column(&t, 1)[..3], [Some("a"), None, Some("c")]);
    // One value fills the block.
    select(&mut t, (0, 3), (2, 3));
    t.paste("2026-01-05 08:00");
    assert_eq!(column(&t, 3)[..3], [Some("2026-01-05 08:00"); 3]);
}

#[test]
fn a_copied_block_pastes_back() {
    let mut t = tab();
    select(&mut t, (0, 0), (1, 2));
    assert_eq!(t.selection_text().as_deref(), Some("0\t\t1\n1\t\t1"));
    t.select_cell(0, 3);
    assert_eq!(t.selection_text().as_deref(), Some("2025-06-21 11:50:14"));
    t.pick_rows(0, false);
    assert_eq!(t.selection_text().as_deref(), Some("0\t\t1\t2025-06-21 11:50:14"));
}

#[test]
fn a_value_of_another_type_is_refused_and_the_old_one_stays() {
    let mut t = tab();
    t.select_cell(0, 3);
    t.start_edit(0, 3);
    type_text(&mut t, "tomorrow");
    assert_eq!(t.edit_value(), None);
    assert!(!t.commit_fill() && t.editing.is_some(), "it stays open to be corrected");
    assert!(!t.commit_edit() && t.editing.is_none());
    assert!(!t.dirty() && t.notice.is_some());
    // Letters never start an edit of a number.
    t.type_over((0, 2), "a");
    assert!(t.editing.is_none());
    // Emptied, a date is NULL; a NOT NULL number can't be.
    t.start_edit(0, 3);
    type_text(&mut t, "");
    assert!(t.commit_edit());
    assert_eq!(t.rows[0].cur[3], None);
    t.start_edit(0, 2);
    type_text(&mut t, "");
    assert!(!t.commit_edit());
}

#[test]
fn opening_and_closing_changes_nothing() {
    let mut t = tab();
    t.rows[0] = RowState::loaded(vec![Some("0".into()), None, Some("1".into()), Some("0000-00-00".into())]);
    for c in 0..4 {
        t.start_edit(0, c);
        assert!(t.commit_edit(), "column {c}");
    }
    assert!(!t.dirty() && t.notice.is_none());
}

#[test]
fn fill_selection_left_empty_changes_nothing() {
    let mut t = tab();
    select(&mut t, (0, 1), (1, 1));
    t.start_fill(0, 1);
    assert!(t.commit_edit());
    assert!(!t.dirty());
    t.start_fill(0, 1);
    type_text(&mut t, "z");
    assert!(t.commit_edit());
    assert_eq!(column(&t, 1)[..3], [Some("z"), Some("z"), None]);
}

#[test]
fn a_row_version_is_read_only() {
    let mut t = tab();
    t.kind = DbKind::SqlServer;
    t.select_cell(0, 3);
    t.start_edit(0, 3);
    assert!(t.editing.is_none() && t.notice.is_some());
    t.fill(&None);
    assert!(!t.dirty());
}
