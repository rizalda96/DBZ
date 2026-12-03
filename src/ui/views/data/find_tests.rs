//! Drives the data tab headless through egui: the find bar must bring a match far
//! down and to the right into view without losing the grid.

use eframe::egui::{self, epaint, Pos2, RawInput, Rect, Shape};

use super::{data_view, DataTab, RowState};
use crate::domain::DbKind;

/// The texts painted inside their clip rect.
fn painted(out: &egui::FullOutput) -> Vec<String> {
    fn walk(s: &Shape, clip: Rect, v: &mut Vec<String>) {
        match s {
            Shape::Vec(list) => list.iter().for_each(|s| walk(s, clip, v)),
            Shape::Text(epaint::TextShape { galley, pos, .. }) if clip.contains(*pos + egui::vec2(1.0, 1.0)) => v.push(galley.text().to_string()),
            _ => {}
        }
    }
    let mut v = vec![];
    out.shapes.iter().for_each(|cs| walk(&cs.shape, cs.clip_rect, &mut v));
    v
}

struct Harness {
    ctx: egui::Context,
    time: f64,
}

impl Harness {
    /// Runs `n` frames (enough for scroll animations) and returns the last one.
    fn frames(&mut self, t: &mut DataTab, n: usize) -> egui::FullOutput {
        let mut last = None;
        for _ in 0..n {
            self.time += 0.1;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 500.0))), time: Some(self.time), ..Default::default() };
            let mut out = self.ctx.run_ui(input, |ui| data_view(ui, t, &mut vec![]));
            out.textures_delta.clear();
            last = Some(out);
        }
        last.expect("n > 0")
    }
}

#[test]
fn find_scrolls_to_a_far_match_and_keeps_the_grid() {
    let mut t = DataTab::new(1, 1, DbKind::MySql, "db".into(), "t".into());
    t.columns = (0..30).map(|i| format!("col{i}")).collect();
    let cell = |r: usize, c: usize| Some(if (r, c) == (40, 25) { "needle".to_string() } else { format!("v{r}_{c}") });
    t.rows = (0..60).map(|r| RowState::loaded((0..30).map(|c| cell(r, c)).collect())).collect();
    let mut h = Harness { ctx: egui::Context::default(), time: 0.0 };
    h.frames(&mut t, 3);
    t.find.open = true;
    t.find.text = "needle".into();
    t.find_first();
    let texts = painted(&h.frames(&mut t, 40));
    // Once in the find box, once in the grid.
    assert_eq!(texts.iter().filter(|s| *s == "needle").count(), 2, "{texts:?}");
    assert!(texts.iter().any(|s| s == "col25") && texts.iter().any(|s| s == "v40_24"));
    // Then a text with no match: the grid stays where it is.
    t.find.text = "asd".into();
    t.find_first();
    let texts = painted(&h.frames(&mut t, 10));
    assert!(texts.iter().any(|s| s == "v40_24"), "{texts:?}");
}
