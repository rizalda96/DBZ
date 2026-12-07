use eframe::egui::text::CharIndex;
use eframe::egui::{self, epaint, Pos2, RawInput, Rect, Shape, TextBuffer};

use super::folded_buffer::FoldedBuffer;
use super::projection::{line_starts, Projection};
use super::code_editor;
use crate::sql::fold_regions;

const SQL: &str = "WITH j AS (\n  SELECT 1 AS id\n)\nSELECT *\nFROM j";

/// The fold key of line `l`.
fn key(text: &str, l: usize) -> usize {
    line_starts(text)[l].1
}

#[test]
fn folded_lines_hide_and_positions_map_both_ways() {
    let p = Projection::new(SQL, &fold_regions(SQL), &[key(SQL, 0)]);
    assert_eq!(p.visible, "WITH j AS (\nSELECT *\nFROM j");
    assert_eq!(p.lines, [0, 3, 4]);
    // "S" of the second shown line is char 12 shown, 30 in the whole text.
    let s = SQL.find("SELECT *").unwrap();
    assert_eq!((p.to_full(12), p.to_visible(s)), (s, 12));
    // The end of the first line stays before the fold; inside it maps to the fold.
    assert_eq!((p.to_full(11), p.to_visible(15)), (11, 11));
    // A range over the fold takes it; one ending at it doesn't, and names it.
    assert_eq!(p.range_to_full(10, 13), (10, s + 1, vec![]));
    assert_eq!(p.range_to_full(11, 12), (s - 1, s, vec![0]));
    assert!(p.spans_fold(10, 13) && !p.spans_fold(11, 12));
}

fn buffer(text: &mut String) -> FoldedBuffer<'_> {
    let k = key(text, 0);
    FoldedBuffer::new(text, vec![k])
}

#[test]
fn typing_after_a_fold_edits_the_whole_text() {
    let mut text = SQL.to_string();
    let mut b = buffer(&mut text);
    b.insert_text("x", CharIndex(12));
    assert_eq!(b.as_str(), "WITH j AS (\nxSELECT *\nFROM j");
    assert!(!b.folds_changed);
    drop(b);
    assert_eq!(text, SQL.replace("SELECT *", "xSELECT *"));
}

#[test]
fn deleting_over_a_fold_removes_it_and_touching_one_opens_it() {
    let mut text = SQL.to_string();
    let mut b = buffer(&mut text);
    // Backspace at the start of the line after the fold: the fold opens.
    b.delete_char_range(CharIndex(11)..CharIndex(12));
    assert!(b.folds.is_empty() && b.folds_changed);
    drop(b);
    assert_eq!(text, SQL.replace(")\nSELECT", ")SELECT"));
    let mut text = SQL.to_string();
    let mut b = buffer(&mut text);
    b.delete_char_range(CharIndex(10)..CharIndex(13));
    drop(b);
    assert_eq!(text, "WITH j AS ELECT *\nFROM j");
}

#[test]
fn a_quote_that_breaks_the_region_opens_the_fold() {
    let mut text = SQL.to_string();
    let mut b = buffer(&mut text);
    b.insert_text("'", CharIndex(11));
    assert!(b.folds.is_empty() && b.folds_changed);
    assert_eq!(b.as_str(), SQL.replacen('(', "('", 1));
}

#[test]
fn undo_replaces_only_what_differs() {
    let mut text = SQL.to_string();
    let mut b = buffer(&mut text);
    b.insert_text("x", CharIndex(12));
    b.replace_with("WITH j AS (\nSELECT *\nFROM j");
    assert!(!b.folds_changed);
    drop(b);
    assert_eq!(text, SQL);
}

/// Runs the editor headless for a few frames with `events` in the first; returns the
/// texts drawn (with their positions) in the last.
fn frames(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) -> Vec<(String, Pos2)> {
    frames_copying(ctx, text, events).0
}

/// Like [`frames`], plus what went to the clipboard.
fn frames_copying(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) -> (Vec<(String, Pos2)>, Option<String>) {
    let mut drawn = vec![];
    let mut copied = None;
    let mut events = Some(events);
    for i in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), events: events.take().unwrap_or_default(), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            code_editor(ui, "t", text, 3);
        });
        out.textures_delta.clear();
        copied = copied.or(out.platform_output.commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(s) => Some(s.clone()),
            _ => None,
        }));
        if i == 2 {
            out.textures_delta.clear();
            drawn = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
        }
    }
    (drawn, copied)
}

fn click(at: Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    vec![egui::Event::PointerMoved(at), button(true), button(false)]
}

#[test]
fn clicking_the_marker_folds_and_unfolds() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    let number_one = drawn.iter().find(|(s, _)| s == "1").expect("line 1 numbered").1;
    // The marker sits right of the numbers, on line 1.
    let marker = Pos2::new(number_one.x + 14.0, number_one.y + 8.0);
    let drawn = frames(&ctx, &mut text, click(marker));
    let numbers: Vec<&str> = drawn.iter().map(|(s, _)| s.as_str()).filter(|s| s.parse::<u32>().is_ok()).collect();
    assert_eq!(numbers, ["1", "4", "5"], "{drawn:?}");
    assert!(drawn.iter().any(|(s, _)| s == "WITH j AS (\nSELECT *\nFROM j") && drawn.iter().any(|(s, _)| s == "⋯"));
    assert_eq!(text, SQL);
    frames(&ctx, &mut text, click(marker));
    let numbers = frames(&ctx, &mut text, vec![]).into_iter().filter(|(s, _)| s.parse::<u32>().is_ok()).count();
    assert_eq!(numbers, 5);
}

/// Where line number `n` is drawn, a little inside it.
fn number_at(drawn: &[(String, Pos2)], n: &str) -> Pos2 {
    let p = drawn.iter().find(|(s, _)| s == n).unwrap_or_else(|| panic!("line {n} numbered")).1;
    Pos2::new(p.x + 2.0, p.y + 8.0)
}

fn button(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// What Copy takes after the frames so far.
fn copied(ctx: &egui::Context, text: &mut String) -> Option<String> {
    frames_copying(ctx, text, vec![egui::Event::Copy]).1
}

#[test]
fn clicking_a_line_number_selects_the_line() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    frames(&ctx, &mut text, click(number_at(&drawn, "2")));
    assert_eq!(copied(&ctx, &mut text).as_deref(), Some("  SELECT 1 AS id\n"));
    // The last line has no newline to take.
    frames(&ctx, &mut text, click(number_at(&drawn, "5")));
    assert_eq!(copied(&ctx, &mut text).as_deref(), Some("FROM j"));
    assert_eq!(text, SQL);
}

#[test]
fn dragging_over_line_numbers_selects_every_line_passed() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    let drag = |text: &mut String, from: &str, to: &str| {
        let (a, b) = (number_at(&drawn, from), number_at(&drawn, to));
        frames(&ctx, text, vec![egui::Event::PointerMoved(a), button(a, true)]);
        frames(&ctx, text, vec![egui::Event::PointerMoved(b)]);
        frames(&ctx, text, vec![button(b, false)]);
    };
    drag(&mut text, "1", "3");
    assert_eq!(copied(&ctx, &mut text).as_deref(), Some("WITH j AS (\n  SELECT 1 AS id\n)\n"));
    drag(&mut text, "4", "2");
    assert_eq!(copied(&ctx, &mut text).as_deref(), Some("  SELECT 1 AS id\n)\nSELECT *\n"));
}

#[test]
fn a_right_click_keeps_the_selection() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    frames(&ctx, &mut text, click(number_at(&drawn, "2")));
    let on_text = Pos2::new(300.0, number_at(&drawn, "4").y);
    let right = |pressed| egui::Event::PointerButton { pos: on_text, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
    frames(&ctx, &mut text, vec![egui::Event::PointerMoved(on_text), right(true), right(false)]);
    assert_eq!(copied(&ctx, &mut text).as_deref(), Some("  SELECT 1 AS id\n"));
}

/// After a line number was clicked, a click in the text only places the cursor.
#[test]
fn a_click_in_the_text_after_a_line_number_selects_nothing() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    frames(&ctx, &mut text, click(number_at(&drawn, "1")));
    frames(&ctx, &mut text, click(Pos2::new(120.0, number_at(&drawn, "4").y)));
    assert_eq!(copied(&ctx, &mut text), None);
    // Dragging in the text selects text, not lines.
    let (a, b) = (Pos2::new(120.0, number_at(&drawn, "2").y), Pos2::new(120.0, number_at(&drawn, "3").y));
    frames(&ctx, &mut text, vec![egui::Event::PointerMoved(a), button(a, true)]);
    frames(&ctx, &mut text, vec![egui::Event::PointerMoved(b)]);
    frames(&ctx, &mut text, vec![button(b, false)]);
    let got = copied(&ctx, &mut text).unwrap_or_default();
    assert!(!got.starts_with("WITH"), "{got:?}");
}

/// The colour of each number in the gutter, and the filled rects, in the last frame.
fn numbers_and_bands(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) -> (Vec<(String, egui::Color32)>, Vec<Rect>) {
    let mut events = Some(events);
    let mut got = (vec![], vec![]);
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), events: events.take().unwrap_or_default(), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            code_editor(ui, "t", text, 3);
        });
        out.textures_delta.clear();
        let numbers = out.shapes.iter().filter_map(|cs| match &cs.shape {
            Shape::Text(t) if t.galley.text().parse::<u32>().is_ok() => Some((t.galley.text().to_string(), t.galley.job.sections[0].format.color)),
            _ => None,
        });
        let bands = out.shapes.iter().filter_map(|cs| match &cs.shape {
            Shape::Rect(r) if r.fill == crate::ui::theme::pal().faint_bg => Some(r.rect),
            _ => None,
        });
        got = (numbers.collect(), bands.collect());
    }
    got
}

#[test]
fn the_cursors_line_stands_out() {
    let ctx = egui::Context::default();
    crate::ui::theme::sync(&ctx);
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    let line4 = number_at(&drawn, "4");
    let (numbers, bands) = numbers_and_bands(&ctx, &mut text, click(Pos2::new(120.0, line4.y)));
    let lit: Vec<&str> = numbers.iter().filter(|(_, c)| *c == crate::ui::theme::pal().text).map(|(n, _)| n.as_str()).collect();
    assert_eq!(lit, ["4"], "{numbers:?}");
    assert_eq!(bands.len(), 1, "{bands:?}");
    assert!(bands[0].y_range().contains(line4.y), "{bands:?} {line4:?}");
    // A selection shows instead of the band; its line number stays lit.
    let shift_home = egui::Event::Key { key: egui::Key::Home, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT };
    let (numbers, bands) = numbers_and_bands(&ctx, &mut text, vec![shift_home]);
    assert!(bands.is_empty(), "{bands:?}");
    assert!(numbers.iter().any(|(n, c)| n == "4" && *c == crate::ui::theme::pal().text));
}

#[test]
fn line_spans_take_the_newlines() {
    use super::gutter::line_span;
    assert_eq!(line_span("ab\ncd\nef", 1, 1), (3, 6));
    assert_eq!(line_span("ab\ncd\nef", 2, 0), (0, 8));
    assert_eq!(line_span("", 0, 0), (0, 0));
}

/// An empty text's one row has no height; scrolled even a little, line 1 lost its number.
#[test]
fn an_empty_editor_scrolled_a_little_numbers_line_one() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    let mut drawn = vec![];
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            egui::ScrollArea::both().auto_shrink(false).vertical_scroll_offset(3.0).show(ui, |ui| {
                code_editor(ui, "t", &mut text, 60);
            });
        });
        out.textures_delta.clear();
        drawn = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, .. }) => Some(galley.text().to_string()), _ => None }).collect();
    }
    assert_eq!(drawn.iter().take(2).collect::<Vec<_>>(), ["1", "2"], "{drawn:?}");
}
#[test]
fn an_outside_change_opens_every_fold() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let number_one = frames(&ctx, &mut text, vec![]).into_iter().find(|(s, _)| s == "1").expect("numbered").1;
    frames(&ctx, &mut text, click(Pos2::new(number_one.x + 14.0, number_one.y + 8.0)));
    text.push_str(";");
    let numbers = frames(&ctx, &mut text, vec![]).into_iter().filter(|(s, _)| s.parse::<u32>().is_ok()).count();
    assert_eq!(numbers, 5);
}

#[test]
fn typing_and_copying_while_folded() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let drawn = frames(&ctx, &mut text, vec![]);
    let number_one = drawn.iter().find(|(s, _)| s == "1").expect("numbered").1;
    frames(&ctx, &mut text, click(Pos2::new(number_one.x + 14.0, number_one.y + 8.0)));
    // Click past the end of the last shown line, then type.
    frames(&ctx, &mut text, click(Pos2::new(700.0, number_one.y + 40.0)));
    frames(&ctx, &mut text, vec![egui::Event::Text("x".into())]);
    assert_eq!(text, format!("{SQL}x"));
    let ctrl = egui::Modifiers::COMMAND;
    let select_all = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: ctrl };
    frames(&ctx, &mut text, vec![select_all]);
    let (_, copied) = frames_copying(&ctx, &mut text, vec![egui::Event::Copy]);
    assert_eq!(copied.as_deref(), Some(text.as_str()));
}