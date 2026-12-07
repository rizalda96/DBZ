//! The SQL editor with line numbers, suggestions while typing and Ctrl+/ to comment
//! lines out (or back in).

use eframe::egui::{self, text_edit::TextEditOutput, Key, Modifiers, Ui, ViewportCommand};

use super::complete_view::{after_edit, take_keys};
use super::{start_run, QueryTab};
use crate::app::Act;
use crate::sql::{beautify, toggle_line_comment, Catalog};
use crate::ui::theme::pal;
use crate::ui::widgets::{code_editor, context_menu, refocus_editor};

/// What the editor's right-click menu was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuCmd {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Run,
    Explain,
    Comment,
    Beautify,
}

const MIN_LINES: usize = 30;

pub(super) fn panel(ui: &mut Ui, t: &mut QueryTab, cat: &Catalog, acts: &mut Vec<Act>) {
    egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().surface)).show(ui, |ui| {
        egui::ScrollArea::both().id_salt(("qed", t.id)).auto_shrink(false).show(ui, |ui| editor(ui, t, cat, acts));
    });
}

fn editor(ui: &mut Ui, t: &mut QueryTab, cat: &Catalog, acts: &mut Vec<Act>) {
    let comment_key = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Slash));
    let keys = take_keys(ui, t);
    let ce = code_editor(ui, ("sql", t.id), &mut t.sql, MIN_LINES);
    let out = &ce.edit;
    if out.response.response.changed() {
        t.dirty = true;
    }
    if let Some(cr) = out.cursor_range {
        let r = cr.as_sorted_char_range();
        t.selection = Some((r.start.0, r.end.0));
    }
    let cmd = menu(&out.response.response, t);
    if (comment_key && out.response.response.has_focus()) || cmd == Some(MenuCmd::Comment) {
        toggle_comment(ui, t, out);
        return;
    }
    if let Some(cmd) = cmd {
        return run_menu(ui, t, out, cmd, acts);
    }
    after_edit(ui, t, &ce, &keys, (cat, acts));
}

/// The right-click menu: clipboard and selection, running, and the SQL tools.
fn menu(resp: &egui::Response, t: &QueryTab) -> Option<MenuCmd> {
    let mut cmd = None;
    context_menu(resp, |ui| {
        let selected = t.has_selection();
        let blank = t.sql.trim().is_empty();
        let mut item = |ui: &mut Ui, label: &str, keys: &str, on: bool, c: MenuCmd| {
            if ui.add_enabled(on, egui::Button::new(label).shortcut_text(keys)).clicked() {
                cmd = Some(c);
                ui.close();
            }
        };
        item(ui, "Cut", "Ctrl+X", selected, MenuCmd::Cut);
        item(ui, "Copy", "Ctrl+C", selected, MenuCmd::Copy);
        item(ui, "Paste", "Ctrl+V", true, MenuCmd::Paste);
        item(ui, "Select All", "Ctrl+A", !t.sql.is_empty(), MenuCmd::SelectAll);
        ui.separator();
        item(ui, if selected { "Run Selected" } else { "Run" }, "Ctrl+R", !blank && !t.running, MenuCmd::Run);
        item(ui, "Explain", "", !blank && !t.running, MenuCmd::Explain);
        ui.separator();
        item(ui, "Comment / Uncomment Lines", "Ctrl+/", true, MenuCmd::Comment);
        item(ui, "Beautify SQL", "", !blank, MenuCmd::Beautify);
    });
    cmd
}

/// Cut, Copy and Paste go through the window like their shortcuts do, so they reach
/// the editor (and its folded lines) next frame; the click on the menu took the
/// keyboard, so the editor gets it back.
fn run_menu(ui: &Ui, t: &mut QueryTab, out: &TextEditOutput, cmd: MenuCmd, acts: &mut Vec<Act>) {
    let id = out.response.response.id;
    refocus_editor(ui.ctx(), id);
    match cmd {
        MenuCmd::Cut => ui.ctx().send_viewport_cmd(ViewportCommand::RequestCut),
        MenuCmd::Copy => ui.ctx().send_viewport_cmd(ViewportCommand::RequestCopy),
        MenuCmd::Paste => ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste),
        MenuCmd::SelectAll => {
            let mut state = out.state.clone();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(out.galley.text().chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), id);
            t.selection = Some((0, t.sql.chars().count()));
        }
        MenuCmd::Run | MenuCmd::Explain => start_run(t, cmd == MenuCmd::Explain, acts),
        MenuCmd::Beautify => {
            t.sql = beautify(&t.sql);
            t.dirty = true;
            t.complete = None;
        }
        MenuCmd::Comment => {}
    }
    ui.ctx().request_repaint();
}

/// Comments the lines the cursor or selection is on, or uncomments them, and keeps
/// the selection on the same text.
fn toggle_comment(ui: &Ui, t: &mut QueryTab, out: &TextEditOutput) {
    let Some(cr) = out.cursor_range else { return };
    let r = cr.as_sorted_char_range();
    let (text, (start, end)) = toggle_line_comment(&t.sql, (r.start.0, r.end.0));
    t.sql = text;
    t.dirty = true;
    t.complete = None;
    t.selection = Some((start, end));
    let mut state = out.state.clone();
    let range = egui::text::CCursorRange::two(egui::text::CCursor::new(start), egui::text::CCursor::new(end));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), out.response.response.id);
    // This frame drew the old text.
    ui.ctx().request_repaint();
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, epaint, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, ViewportCommand, ViewportId};

    use super::{editor, QueryTab};
    use crate::app::Act;
    use crate::sql::Catalog;

    const SQL: &str = "select 1;\nselect 2;";

    struct Frame {
        texts: Vec<(String, Pos2)>,
        commands: Vec<ViewportCommand>,
        copied: Option<String>,
    }

    /// Runs the editor for a few frames with `events` in the first; the last frame's
    /// texts, and every window command asked for.
    fn frames(ctx: &egui::Context, t: &mut QueryTab, acts: &mut Vec<Act>, events: Vec<Event>) -> Frame {
        let cat = Catalog { tables: &[], routines: &[], columns: None, templates: None };
        let mut events = Some(events);
        let mut f = Frame { texts: vec![], commands: vec![], copied: None };
        for _ in 0..3 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), events: events.take().unwrap_or_default(), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| editor(ui, t, &cat, acts));
            out.textures_delta.clear();
            f.copied = f.copied.or(out.platform_output.commands.iter().find_map(|c| match c { egui::OutputCommand::CopyText(s) => Some(s.clone()), _ => None }));
            f.commands.extend(out.viewport_output.get(&ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default());
            f.texts = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
        }
        f
    }

    fn press(at: Pos2, button: PointerButton) -> Vec<Event> {
        let b = |pressed| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::default() };
        vec![Event::PointerMoved(at), b(true), b(false)]
    }

    /// Right-clicks the text, then clicks the menu entry `label` the way a mouse does:
    /// move, press and release each in their own frames.
    fn pick(ctx: &egui::Context, t: &mut QueryTab, acts: &mut Vec<Act>, label: &str) -> Frame {
        let shown = frames(ctx, t, acts, press(Pos2::new(300.0, 8.0), PointerButton::Secondary));
        let at = shown.texts.iter().find(|(s, _)| s == label).unwrap_or_else(|| panic!("no {label} in {:?}", shown.texts)).1 + egui::vec2(4.0, 6.0);
        let mut steps = press(at, PointerButton::Primary).into_iter().map(|e| frames(ctx, t, acts, vec![e]));
        let (_, mut pressed, released) = (steps.next(), steps.next().unwrap(), steps.next().unwrap());
        pressed.commands.extend(released.commands);
        pressed
    }

    fn tab() -> QueryTab {
        QueryTab::new(1, 1, "db".into(), SQL.into())
    }

    #[test]
    fn copy_works_on_the_right_clicked_selection() {
        let (ctx, mut t, mut acts) = (egui::Context::default(), tab(), vec![]);
        frames(&ctx, &mut t, &mut acts, vec![]);
        frames(&ctx, &mut t, &mut acts, press(Pos2::new(300.0, 8.0), PointerButton::Primary));
        let select_all = Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
        frames(&ctx, &mut t, &mut acts, vec![select_all]);
        let f = pick(&ctx, &mut t, &mut acts, "Copy");
        assert!(f.commands.contains(&ViewportCommand::RequestCopy), "{:?}", f.commands);
        assert_eq!(t.selection, Some((0, SQL.len())));
        // What the window sends back for RequestCopy.
        assert_eq!(frames(&ctx, &mut t, &mut acts, vec![Event::Copy]).copied.as_deref(), Some(SQL));
    }

    #[test]
    fn select_all_and_run_from_the_menu() {
        let (ctx, mut t, mut acts) = (egui::Context::default(), tab(), vec![]);
        frames(&ctx, &mut t, &mut acts, vec![]);
        pick(&ctx, &mut t, &mut acts, "Select All");
        assert_eq!(t.selection, Some((0, SQL.len())));
        let f = pick(&ctx, &mut t, &mut acts, "Paste");
        assert!(f.commands.contains(&ViewportCommand::RequestPaste), "{:?}", f.commands);
        pick(&ctx, &mut t, &mut acts, "Run Selected");
        assert!(t.running && acts.iter().any(|a| matches!(a, Act::Send(1, _))));
    }
}
