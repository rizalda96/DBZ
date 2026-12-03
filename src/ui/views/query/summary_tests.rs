//! Draws a query tab headless with the Summary open: the totals and every statement's
//! row must show inside the result panel.

use std::time::{Duration, SystemTime};

use eframe::egui::{self, epaint, Pos2, RawInput, Rect, Shape};

use super::{editor_with_results, QueryTab, SUMMARY_VIEW};
use crate::domain::{ScriptRun, StatementRun};
use crate::sql::Catalog;

/// The texts drawn in the last of a few frames, with where they are.
fn painted(t: &mut QueryTab, height: f32) -> Vec<(String, Pos2)> {
    painted_with(t, height, vec![vec![]; 4])
}

/// Like [`painted`], one frame per entry of `frames`, each with those input events.
fn painted_with(t: &mut QueryTab, height: f32, frames: Vec<Vec<egui::Event>>) -> Vec<(String, Pos2)> {
    let ctx = egui::Context::default();
    let cat = Catalog::default();
    let mut texts = vec![];
    for (i, events) in frames.into_iter().enumerate() {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, height))), time: Some(i as f64 * 0.1), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| editor_with_results(ui, t, &cat, &mut vec![]));
        });
        out.textures_delta.clear();
        texts = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) if cs.clip_rect.contains(*pos + egui::vec2(1.0, 1.0)) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
    }
    texts
}

#[test]
fn summary_shows_totals_and_each_statement() {
    let mut t = QueryTab::new(1, 1, "db".into(), "select 1".into());
    let ms = Duration::from_millis(3);
    let statements = vec![StatementRun::done("SELECT 1", &[], ms), StatementRun::failed("SELECT 'x'::uuid", "ERROR: invalid input".into(), ms)];
    t.summary = Some(ScriptRun { statements, started: SystemTime::now(), elapsed: ms });
    t.view = SUMMARY_VIEW;
    let texts = painted(&mut t, 600.0);
    let at = |s: &str| texts.iter().find(|(x, _)| x == s).map(|(_, p)| *p).unwrap_or_else(|| panic!("{s:?} not drawn in {texts:?}"));
    // Totals on top, then the grid's header, then its rows.
    let (processed, header, failed) = (at("Processed Query:"), at("Query Time"), at("ERROR: invalid input"));
    at("Elapsed Time:");
    at("Show Errors Only");
    assert!(processed.y < header.y && header.y < at("SELECT 1").y && at("SELECT 1").y < failed.y);
    t.errors_only = true;
    let texts = painted(&mut t, 600.0);
    assert!(!texts.iter().any(|(s, _)| s == "SELECT 1") && texts.iter().any(|(s, _)| s == "SELECT 'x'::uuid"));
}

fn summary_tab() -> QueryTab {
    let mut t = QueryTab::new(1, 1, "db".into(), "select 1".into());
    let ms = Duration::from_millis(3);
    t.summary = Some(ScriptRun { statements: (0..40).map(|i| StatementRun::done(&format!("SELECT {i}"), &[], ms)).collect(), started: SystemTime::now(), elapsed: ms });
    t.view = SUMMARY_VIEW;
    t
}

#[test]
fn summary_panel_resizes_both_ways() {
    let tab_label_y = |frames: Vec<Vec<egui::Event>>| {
        let texts = painted_with(&mut summary_tab(), 600.0, frames);
        texts.iter().find(|(s, _)| s == "Summary").map(|(_, p)| p.y).expect("tab strip drawn")
    };
    let top = tab_label_y(vec![vec![]; 3]) - 6.0;
    let drag = |to: f32| {
        let press = |y: f32, pressed: bool| egui::Event::PointerButton { pos: egui::pos2(500.0, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mv = |y: f32| egui::Event::PointerMoved(egui::pos2(500.0, y));
        let mut frames = vec![vec![], vec![], vec![mv(top)], vec![press(top, true)]];
        frames.extend((1..=5).map(|k| vec![mv(top + (to - top) * k as f32 / 5.0)]));
        frames.extend([vec![press(to, false)], vec![], vec![]]);
        tab_label_y(frames) - 6.0
    };
    let lower = drag(top + 150.0);
    let higher = drag(top - 150.0);
    assert!((lower - (top + 150.0)).abs() < 12.0, "shrink: {top} -> {lower}");
    assert!((higher - (top - 150.0)).abs() < 12.0, "grow: {top} -> {higher}");
}