//! Suggestions while typing SQL, in a list under the word being typed. Up/Down choose,
//! Enter or Tab inserts, Esc closes, Ctrl+Space opens it with nothing typed.

use eframe::egui::{self, vec2, Align2, FontId, Key, Modifiers, Sense, Ui};

use super::{CompletePopup, QueryTab};
use crate::app::Act;
use crate::sql::{complete, insert_completion, typed_at, Catalog, Completion};
use crate::ui::theme::pal;
use crate::ui::widgets::CodeEditorOutput;

const WIDTH: f32 = 380.0;
const ROW_HEIGHT: f32 = 22.0;
const MAX_HEIGHT: f32 = 240.0;
/// Where the name starts, after the kind tag.
const NAME_X: f32 = 50.0;
const DETAIL_CHARS: usize = 28;

/// Keys taken from the editor while the list is open.
#[derive(Default)]
pub(super) struct Keys {
    up: bool,
    down: bool,
    accept: bool,
    close: bool,
    force: bool,
}

/// Takes the list's keys before the editor sees them, so Enter inserts instead of
/// breaking the line.
pub(super) fn take_keys(ui: &Ui, t: &QueryTab) -> Keys {
    let force = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Space));
    if t.complete.is_none() {
        return Keys { force, ..Keys::default() };
    }
    ui.input_mut(|i| Keys {
        up: i.consume_key(Modifiers::NONE, Key::ArrowUp),
        down: i.consume_key(Modifiers::NONE, Key::ArrowDown),
        accept: i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab),
        close: i.consume_key(Modifiers::NONE, Key::Escape),
        force,
    })
}

/// After the editor ran: moves the choice, inserts it, or refreshes the list for the
/// word at the cursor.
pub(super) fn after_edit(ui: &Ui, t: &mut QueryTab, ce: &CodeEditorOutput, keys: &Keys, (cat, acts): (&Catalog, &mut Vec<Act>)) {
    let out = &ce.edit;
    let resp = &out.response.response;
    let Some(cursor) = out.cursor_range.map(|r| r.primary.index.0) else { return };
    if keys.close {
        t.complete = None;
        return;
    }
    if let Some(p) = t.complete.as_mut() {
        p.step(keys.down, keys.up);
    }
    let clicked = t.complete.as_ref().and_then(|p| popup(ui, ce, t.id, p));
    let chosen = clicked.or(t.complete.as_ref().filter(|_| keys.accept).map(|p| p.selected));
    if let Some(i) = chosen {
        accept(ui, t, out, i);
        return;
    }
    if !resp.has_focus() {
        t.complete = None;
        return;
    }
    if resp.changed() || keys.force || t.complete.is_some() {
        let force = keys.force || t.complete.as_ref().is_some_and(|p| p.forced);
        refresh(t, cursor, force, cat, acts);
    }
}

/// Suggestions for the word at `cursor`; asks the app for columns not loaded yet.
fn refresh(t: &mut QueryTab, cursor: usize, force: bool, cat: &Catalog, acts: &mut Vec<Act>) {
    let Some(typed) = typed_at(&t.sql, cursor, force) else {
        t.complete = None;
        return;
    };
    let found = complete(&t.sql, &typed, cat);
    if !found.missing.is_empty() {
        acts.push(Act::WantColumns(t.cid, t.db.clone(), found.missing));
    }
    // The choice stays while the list is the same; a new list starts at the top.
    let selected = t.complete.as_ref().filter(|p| p.items == found.items).map_or(0, |p| p.selected);
    t.complete = (!found.items.is_empty()).then(|| CompletePopup::new(found.items, selected, (typed.start, cursor), force));
}

/// Puts item `i` in place of the typed word and moves the cursor after it (or to its `$0`).
fn accept(ui: &Ui, t: &mut QueryTab, out: &egui::text_edit::TextEditOutput, i: usize) {
    let Some(p) = t.complete.take() else { return };
    let Some(item) = p.items.get(i) else { return };
    let cursor = insert_completion(&mut t.sql, (p.start, p.end), &item.insert);
    t.dirty = true;
    let id = out.response.response.id;
    let mut state = out.state.clone();
    let at = egui::text::CCursor::new(cursor);
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(at)));
    state.store(ui.ctx(), id);
    // A click on the list took the keyboard from the editor; give it back.
    ui.memory_mut(|m| m.request_focus(id));
}

/// Draws the list under the typed word; returns the row pressed.
fn popup(ui: &Ui, ce: &CodeEditorOutput, tab: u64, p: &CompletePopup) -> Option<usize> {
    let word = ce.edit.galley.pos_from_cursor(egui::text::CCursor::new(ce.visible_index(p.start)));
    let pos = ce.edit.galley_pos + word.left_bottom().to_vec2() + vec2(0.0, 2.0);
    let area = egui::Area::new(egui::Id::unique(("sql_complete", tab))).order(egui::Order::Foreground).fixed_pos(pos);
    area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).inner_margin(2.0).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(MAX_HEIGHT).show(ui, |ui| rows(ui, p)).inner
        })
        .inner
    })
    .inner
}

fn rows(ui: &mut Ui, p: &CompletePopup) -> Option<usize> {
    let mut pressed = None;
    for (i, item) in p.items.iter().enumerate() {
        let resp = row(ui, item, i == p.selected);
        if i == p.selected {
            resp.scroll_to_me(None);
        }
        // On press: the editor gives up the keyboard as soon as the button goes down.
        if resp.hovered() && ui.input(|inp| inp.pointer.primary_pressed()) {
            pressed = Some(i);
        }
    }
    pressed
}

fn row(ui: &mut Ui, item: &Completion, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(WIDTH, ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if selected || resp.hovered() {
        painter.rect_filled(rect, 2.0, pal().sel_bg);
    }
    let mid = rect.left_center();
    painter.text(mid + vec2(6.0, 0.0), Align2::LEFT_CENTER, item.kind.tag(), FontId::monospace(10.5), pal().muted);
    painter.text(mid + vec2(NAME_X, 0.0), Align2::LEFT_CENTER, &item.label, FontId::monospace(12.5), pal().text);
    let detail: String = item.detail.lines().next().unwrap_or_default().chars().take(DETAIL_CHARS).collect();
    painter.text(rect.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, detail, FontId::proportional(11.0), pal().text_dim);
    resp
}
