//! Blocks of cells and the typed cell editors, driven through the drawn grid.

use eframe::egui::{self, vec2, Event, Key, Modifiers, PointerButton, Pos2};

use super::grid_tests::{click_at, placed};
use super::{DataTab, RowState};
use crate::domain::{DbKind, FieldDef};

fn tab() -> DataTab {
    let mut t = DataTab::new(21, 1, DbKind::PostgreSql, "db".into(), "t".into());
    let def = |name: &str, ty: &str| FieldDef { name: name.into(), ty: ty.into(), ..Default::default() };
    t.fields = vec![def("name", "text"), def("qty", "integer"), def("active", "boolean"), def("created", "timestamp")];
    t.columns = t.fields.iter().map(|f| f.name.clone()).collect();
    let row = |i: usize| vec![Some(format!("n{i}")), Some(format!("{i}0")), Some("t".into()), Some("2025-06-21 11:50:14".into())];
    t.rows = (1..=4).map(|i| RowState::loaded(row(i))).collect();
    t
}

fn at(texts: &[(String, Pos2)], text: &str) -> Pos2 {
    texts.iter().find(|(s, _)| s == text).unwrap_or_else(|| panic!("no {text} in {texts:?}")).1 + vec2(4.0, 6.0)
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn column(t: &DataTab, c: usize) -> Vec<Option<&str>> {
    t.rows.iter().map(|r| r.cur[c].as_deref()).collect()
}

/// Presses on `from`, moves to `to` and lets go there.
fn drag(ctx: &egui::Context, t: &mut DataTab, from: Pos2, to: Pos2) {
    placed(ctx, t, vec![Event::PointerMoved(from)]);
    placed(ctx, t, vec![button(from, true)]);
    placed(ctx, t, vec![Event::PointerMoved(to)]);
    placed(ctx, t, vec![button(to, false)]);
}

#[test]
fn typing_over_dragged_cells_fills_them() {
    let ctx = egui::Context::default();
    let mut t = tab();
    let shown = placed(&ctx, &mut t, vec![]);
    drag(&ctx, &mut t, at(&shown, "n1"), at(&shown, "n3"));
    assert_eq!(t.cell_range().map(|r| r.count()), Some(3));
    let typing = placed(&ctx, &mut t, vec![Event::Text("x".into())]);
    assert!(typing.iter().any(|(s, _)| s.contains("goes to all 3 selected cells")), "{typing:?}");
    placed(&ctx, &mut t, vec![Event::Text("y".into())]);
    placed(&ctx, &mut t, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(column(&t, 0), [Some("xy"), Some("xy"), Some("xy"), Some("n4")]);
    assert!(t.editing.is_none());
}

/// Double-clicking one cell of the block, typing and saving right away.
#[test]
fn ctrl_s_after_editing_one_cell_of_a_block_saves_all_of_it() {
    let ctx = egui::Context::default();
    let mut t = tab();
    let shown = placed(&ctx, &mut t, vec![]);
    drag(&ctx, &mut t, at(&shown, "n1"), at(&shown, "n3"));
    for _ in 0..2 {
        placed(&ctx, &mut t, click_at(at(&shown, "n2")));
    }
    assert!(t.editing.is_some());
    placed(&ctx, &mut t, vec![Event::Text("!".into())]);
    placed(&ctx, &mut t, vec![press(Key::S, Modifiers::COMMAND)]);
    assert_eq!(column(&t, 0), [Some("n2!"), Some("n2!"), Some("n2!"), Some("n4")]);
    assert_eq!((t.saving, t.change_statements().len()), (true, 3));
}

#[test]
fn enter_confirms_and_moves_down_and_escape_cancels() {
    let ctx = egui::Context::default();
    let mut t = tab();
    let shown = placed(&ctx, &mut t, vec![]);
    placed(&ctx, &mut t, click_at(at(&shown, "10")));
    assert_eq!(t.sel, Some((0, 1)));
    placed(&ctx, &mut t, vec![Event::Text("7".into())]);
    placed(&ctx, &mut t, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!((column(&t, 1)[0], t.sel), (Some("7"), Some((1, 1))));
    placed(&ctx, &mut t, vec![Event::Text("8".into())]);
    placed(&ctx, &mut t, vec![press(Key::Escape, Modifiers::NONE)]);
    assert_eq!((column(&t, 1)[1], t.editing.is_none()), (Some("20"), true));
    // A number box takes no letters.
    placed(&ctx, &mut t, vec![Event::Text("a".into())]);
    assert!(t.editing.is_none());
}

#[test]
fn copy_paste_and_delete_work_on_the_block() {
    let ctx = egui::Context::default();
    let mut t = tab();
    let shown = placed(&ctx, &mut t, vec![]);
    placed(&ctx, &mut t, click_at(at(&shown, "n2")));
    placed(&ctx, &mut t, vec![Event::Paste("a\t5\nb\t6\n".into())]);
    assert_eq!((column(&t, 0), column(&t, 1)), (vec![Some("n1"), Some("a"), Some("b"), Some("n4")], vec![Some("10"), Some("5"), Some("6"), Some("40")]));
    assert_eq!(t.selection_text().as_deref(), Some("a\t5\nb\t6"));
    placed(&ctx, &mut t, vec![press(Key::Delete, Modifiers::NONE)]);
    assert_eq!(column(&t, 1), [Some("10"), None, None, Some("40")]);
}

#[test]
fn a_timestamp_cell_opens_a_calendar_and_a_boolean_a_list() {
    let ctx = egui::Context::default();
    let mut t = tab();
    let shown = placed(&ctx, &mut t, vec![]);
    placed(&ctx, &mut t, click_at(at(&shown, "n1")));
    t.select_cell(0, 3);
    placed(&ctx, &mut t, vec![press(Key::F2, Modifiers::NONE)]);
    let open = placed(&ctx, &mut t, vec![]);
    assert!(open.iter().any(|(s, _)| s == "June 2025") && open.iter().any(|(s, _)| s == "Hour"), "{open:?}");
    placed(&ctx, &mut t, click_at(at(&open, "3")));
    assert!(t.editing.is_some(), "the time may still follow");
    placed(&ctx, &mut t, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(column(&t, 3)[0], Some("2025-06-03 11:50:14"));
    t.select_cell(1, 2);
    placed(&ctx, &mut t, vec![press(Key::F2, Modifiers::NONE)]);
    let open = placed(&ctx, &mut t, vec![]);
    placed(&ctx, &mut t, click_at(at(&open, "false")));
    assert_eq!((column(&t, 2)[1], t.editing.is_none()), (Some("f"), true));
}
