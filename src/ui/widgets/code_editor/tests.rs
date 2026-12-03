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
    let marker = Pos2::new(number_one.x + 8.0, number_one.y + 8.0);
    let drawn = frames(&ctx, &mut text, click(marker));
    let numbers: Vec<&str> = drawn.iter().map(|(s, _)| s.as_str()).filter(|s| s.parse::<u32>().is_ok()).collect();
    assert_eq!(numbers, ["1", "4", "5"], "{drawn:?}");
    assert!(drawn.iter().any(|(s, _)| s == "WITH j AS (\nSELECT *\nFROM j") && drawn.iter().any(|(s, _)| s == "⋯"));
    assert_eq!(text, SQL);
    frames(&ctx, &mut text, click(marker));
    let numbers = frames(&ctx, &mut text, vec![]).into_iter().filter(|(s, _)| s.parse::<u32>().is_ok()).count();
    assert_eq!(numbers, 5);
}

#[test]
fn an_outside_change_opens_every_fold() {
    let ctx = egui::Context::default();
    let mut text = SQL.to_string();
    let number_one = frames(&ctx, &mut text, vec![]).into_iter().find(|(s, _)| s == "1").expect("numbered").1;
    frames(&ctx, &mut text, click(Pos2::new(number_one.x + 8.0, number_one.y + 8.0)));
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
    frames(&ctx, &mut text, click(Pos2::new(number_one.x + 8.0, number_one.y + 8.0)));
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