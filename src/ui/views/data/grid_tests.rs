use eframe::egui::{self, epaint, Event, Pos2, RawInput, Rect, Shape};

use super::{data_view, DataTab, RowState};
use crate::domain::DbKind;

fn tab(id: u64, n_cols: usize, n_rows: usize) -> DataTab {
    let mut t = DataTab::new(id, 1, DbKind::SqlServer, "db".into(), "t".into());
    t.columns = (0..n_cols).map(|c| format!("col{c}")).collect();
    t.rows = (0..n_rows).map(|r| RowState::loaded((0..n_cols).map(|c| Some(format!("r{r}c{c}"))).collect())).collect();
    t
}

/// Runs the tab with `events` in the first frame, then for as long as egui asks for
/// more frames (up to 5); the texts drawn in the first frame and in the last.
fn draw(ctx: &egui::Context, t: &mut DataTab, events: Vec<Event>) -> (Vec<String>, Vec<String>) {
    let mut events = Some(events);
    let (mut first, mut last) = (vec![], vec![]);
    for i in 0..5 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 600.0))), events: events.take().unwrap_or_default(), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| data_view(ui, t, &mut vec![]));
        out.textures_delta.clear();
        let texts: Vec<String> = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, .. }) => Some(galley.text().to_string()), _ => None }).collect();
        if i == 0 {
            first = texts.clone();
        }
        last = texts;
        // Nothing else draws another frame while the user does nothing.
        let again = out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        if !again && i > 0 {
            break;
        }
    }
    (first, last)
}

fn scroll(delta: egui::Vec2) -> Vec<Event> {
    let at = Pos2::new(500.0, 300.0);
    vec![Event::PointerMoved(at), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }]
}

#[test]
fn a_new_tab_shows_its_header_and_rows() {
    let ctx = egui::Context::default();
    let (first, _) = draw(&ctx, &mut tab(7, 3, 5), vec![]);
    assert!(first.iter().any(|s| s == "col0") && first.iter().any(|s| s == "r0c0"), "{first:?}");
}

/// Tab ids start at 1 every run and egui keeps scroll positions between runs, so a
/// new tab can find the scroll position of an older, wider and longer table.
#[test]
fn scroll_positions_left_by_an_earlier_tab_with_the_same_id_dont_hide_the_table() {
    let ctx = egui::Context::default();
    let mut old = tab(7, 60, 1000);
    draw(&ctx, &mut old, vec![]);
    for _ in 0..20 {
        draw(&ctx, &mut old, scroll(egui::vec2(-2000.0, -3000.0)));
    }
    let (_, scrolled) = draw(&ctx, &mut old, vec![]);
    assert!(!scrolled.iter().any(|s| s == "col0"), "the old table scrolled away: {scrolled:?}");
    // Its first frame may come out empty; DBZ draws the next one itself.
    let (_, last) = draw(&ctx, &mut tab(7, 3, 5), vec![]);
    assert!(last.iter().any(|s| s == "col0") && last.iter().any(|s| s == "r0c0"), "{last:?}");
}

/// Frames of `size` with no input.
fn frames_of(ctx: &egui::Context, t: &mut DataTab, size: egui::Vec2) -> Vec<String> {
    let mut texts = vec![];
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| data_view(ui, t, &mut vec![]));
        out.textures_delta.clear();
        texts = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, .. }) => Some(galley.text().to_string()), _ => None }).collect();
    }
    texts
}

/// `ctx`'s memory saved and loaded back, as between two runs, with every saved
/// horizontal scroll offset turned into NaN (as found in a real app.ron).
fn reload_with_nan_offsets(ctx: &egui::Context) {
    let saved = ron::to_string(&ctx.memory(|m| m.clone())).expect("memory");
    let broken = saved.replace("offset:(x:0.0,", "offset:(x:NaN,");
    assert_ne!(saved, broken, "no scroll positions to break");
    let memory: egui::Memory = ron::from_str(&broken).expect("broken memory");
    ctx.memory_mut(|m| *m = memory);
}

/// egui keeps scroll positions between runs, and a saved one can hold a NaN offset.
/// Clamping leaves NaN as it is, so everything in that scroll area was drawn nowhere:
/// a blank grid with only its row gutter, in every later run.
#[test]
fn saved_nan_scroll_positions_are_dropped_at_start() {
    let ctx = egui::Context::default();
    let mut t = tab(7, 21, 50);
    frames_of(&ctx, &mut t, egui::vec2(1000.0, 600.0));
    reload_with_nan_offsets(&ctx);
    crate::ui::widgets::forget_scroll_positions(&ctx);
    let shown = frames_of(&ctx, &mut t, egui::vec2(1000.0, 600.0));
    assert!(shown.iter().any(|s| s == "col0") && shown.iter().any(|s| s == "r0c0"), "{shown:?}");
}

/// A scroll area whose offset turned NaN during a run gets a fresh one.
#[test]
fn a_nan_scroll_position_heals() {
    use crate::ui::widgets::heal_scroll;
    let ctx = egui::Context::default();
    let run = |ctx: &egui::Context| {
        let mut texts = vec![];
        for _ in 0..2 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                heal_scroll(ui, "probe");
                egui::ScrollArea::horizontal().id_salt("probe").show(ui, |ui| ui.label("inside"));
            });
            out.textures_delta.clear();
            texts = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(t) => Some((t.galley.text().to_string(), t.pos.x)), _ => None }).collect::<Vec<_>>();
        }
        texts
    };
    run(&ctx);
    reload_with_nan_offsets(&ctx);
    let texts = run(&ctx);
    assert!(texts.iter().any(|(s, x)| s == "inside" && x.is_finite()), "{texts:?}");
}

/// The texts drawn, with where, after a few frames with `events` in the first.
pub(super) fn placed(ctx: &egui::Context, t: &mut DataTab, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let mut events = Some(events);
    let mut texts = vec![];
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 600.0))), events: events.take().unwrap_or_default(), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| data_view(ui, t, &mut vec![]));
        out.textures_delta.clear();
        texts = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
    }
    texts
}

/// The form button is the last one in the bottom right corner.
#[test]
fn the_bottom_right_button_opens_the_form() {
    let ctx = egui::Context::default();
    let mut t = tab(7, 3, 5);
    placed(&ctx, &mut t, vec![]);
    let click = |at: Pos2| {
        let b = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        vec![Event::PointerMoved(at), b(true), b(false)]
    };
    let spots = (0..8).flat_map(|i| (0..6).map(move |j| Pos2::new(996.0 - i as f32 * 4.0, 552.0 + j as f32 * 4.0)));
    let hit = spots.into_iter().find(|&at| {
        placed(&ctx, &mut t, click(at));
        t.form
    });
    let at = hit.expect("a form button in the bottom right corner");
    assert!(placed(&ctx, &mut t, vec![]).iter().any(|(s, _)| s == "col2"));
    // The grid button is just left of it.
    let back = (20..40).map(|dx| at - egui::vec2(dx as f32, 0.0)).find(|&p| {
        placed(&ctx, &mut t, click(p));
        !t.form
    });
    assert!(back.is_some(), "no grid button left of {at:?}");
}

#[test]
fn the_form_shows_one_record_and_edits_it() {
    let ctx = egui::Context::default();
    let mut t = tab(7, 3, 5);
    placed(&ctx, &mut t, vec![]);
    t.set_form(true);
    let shown = placed(&ctx, &mut t, vec![]);
    let names: Vec<&str> = shown.iter().map(|(s, _)| s.as_str()).collect();
    assert!(names.contains(&"col1") && names.contains(&"r0c1") && !names.contains(&"r1c1"), "{names:?}");
    assert!(names.contains(&"Record 1 of 5 in page 1"), "{names:?}");
    // Click into col1's box and type at its end.
    let value = shown.iter().find(|(s, _)| s == "r0c1").expect("value").1 + egui::vec2(60.0, 6.0);
    let b = |pressed| Event::PointerButton { pos: value, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    placed(&ctx, &mut t, vec![Event::PointerMoved(value), b(true), b(false)]);
    let end = Event::Key { key: egui::Key::End, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    placed(&ctx, &mut t, vec![end, Event::Text("!".into())]);
    assert_eq!(t.rows[0].cur[1].as_deref(), Some("r0c1!"));
    assert!(t.dirty());
    t.step_record(super::form_state::RecordMove::Next);
    let names: Vec<String> = placed(&ctx, &mut t, vec![]).into_iter().map(|(s, _)| s).collect();
    assert!(names.iter().any(|s| s == "r1c1") && names.iter().any(|s| s == "Record 2 of 5 in page 1"), "{names:?}");
}

pub(super) fn click_at(at: Pos2) -> Vec<Event> {
    let b = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    vec![Event::PointerMoved(at), b(true), b(false)]
}

/// A table of a bool, a number and a timestamp, shown in the form.
fn typed_tab() -> DataTab {
    use crate::domain::FieldDef;
    let mut t = DataTab::new(9, 1, DbKind::PostgreSql, "db".into(), "t".into());
    let def = |name: &str, ty: &str| FieldDef { name: name.into(), ty: ty.into(), ..Default::default() };
    t.fields = vec![def("is_active", "boolean"), def("qty", "integer"), def("created_at", "timestamp with time zone")];
    t.columns = t.fields.iter().map(|f| f.name.clone()).collect();
    t.rows = vec![RowState::loaded(vec![Some("t".into()), Some("12".into()), Some("2025-06-21 11:50:14+07".into())])];
    t.set_form(true);
    t
}

#[test]
fn the_form_fits_each_input_to_its_type() {
    let ctx = egui::Context::default();
    let mut t = typed_tab();
    let shown = placed(&ctx, &mut t, vec![]);
    let at = |s: &[(String, Pos2)], text: &str| s.iter().find(|(x, _)| x == text).unwrap_or_else(|| panic!("no {text} in {s:?}")).1;
    // A tick box, not the letter t.
    assert!(!shown.iter().any(|(s, _)| s == "t"), "{shown:?}");
    let label = at(&shown, "is_active");
    placed(&ctx, &mut t, click_at(Pos2::new(8.0 + 180.0 + 18.0, label.y + 6.0)));
    assert_eq!(t.rows[0].cur[0].as_deref(), Some("f"));
    // The number box keeps digits only.
    let qty = at(&shown, "12") + egui::vec2(4.0, 6.0);
    placed(&ctx, &mut t, click_at(qty));
    let end = Event::Key { key: egui::Key::End, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    placed(&ctx, &mut t, vec![end.clone(), Event::Text("x".into())]);
    assert_eq!(t.rows[0].cur[1].as_deref(), Some("12"));
    placed(&ctx, &mut t, vec![end, Event::Text("3".into())]);
    assert_eq!(t.rows[0].cur[1].as_deref(), Some("123"));
    // The calendar sets the date and keeps the time.
    let shown = placed(&ctx, &mut t, vec![]);
    let open = placed(&ctx, &mut t, click_at(at(&shown, "📅") + egui::vec2(4.0, 6.0)));
    assert!(open.iter().any(|(s, _)| s == "June 2025"), "{open:?}");
    placed(&ctx, &mut t, click_at(at(&open, "3") + egui::vec2(3.0, 6.0)));
    assert_eq!(t.rows[0].cur[2].as_deref(), Some("2025-06-03 11:50:14+07"));
}

/// Loads a real table the way DBZ does and draws it: `DBZ_TEST_MSSQL="host"` (Windows
/// Authentication) and `DBZ_TEST_TABLE="db.table"`, then
/// `cargo test -- --ignored live_table_draws --nocapture`.
#[test]
#[ignore]
fn live_table_draws() {
    use crate::domain::{ConnConfig, SqlAuth};
    use crate::worker::{answer, Resp};

    let host = std::env::var("DBZ_TEST_MSSQL").expect("DBZ_TEST_MSSQL is not set");
    let spec = std::env::var("DBZ_TEST_TABLE").expect("DBZ_TEST_TABLE is not set");
    let (db, table) = spec.split_once('.').expect("db.table");
    let cfg = ConnConfig { host, trust_cert: true, auth: SqlAuth::Windows, user: String::new(), ..ConnConfig::blank(1, DbKind::SqlServer) };
    let mut d = crate::db::open_driver(&cfg).unwrap_or_else(|e| panic!("connect: {}", e));
    let mut t = DataTab::new(3, 1, DbKind::SqlServer, db.into(), table.into());
    let Resp::TableData { result, .. } = answer(d.as_mut(), &cfg, t.reload_req()) else { panic!("not table data") };
    let (fields, rs, total) = result.unwrap_or_else(|e| panic!("load: {}", e));
    t.loading = false;
    t.fields = fields;
    t.columns = rs.columns;
    t.rows = rs.rows.into_iter().map(RowState::loaded).collect();
    t.total = total;
    println!("LOADED {} columns, {} rows; first row {:?}", t.columns.len(), t.rows.len(), t.rows.first().map(|r| &r.cur));
    let ctx = egui::Context::default();
    let (first, last) = draw(&ctx, &mut t, vec![]);
    println!("FIRST {:?}", first.iter().take(40).collect::<Vec<_>>());
    println!("LAST {:?}", last.iter().take(40).collect::<Vec<_>>());
    assert!(last.iter().any(|s| s == "ID"), "{last:?}");
}
