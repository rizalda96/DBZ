//! The SQL editor with line numbers, suggestions while typing and Ctrl+/ to comment
//! lines out (or back in).

use eframe::egui::{self, text_edit::TextEditOutput, Key, Modifiers, Ui};

use super::complete_view::{after_edit, take_keys};
use super::QueryTab;
use crate::app::Act;
use crate::sql::{toggle_line_comment, Catalog};
use crate::ui::theme::pal;
use crate::ui::widgets::code_editor;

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
    if comment_key && out.response.response.has_focus() {
        toggle_comment(ui, t, out);
        return;
    }
    after_edit(ui, t, &ce, &keys, (cat, acts));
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
