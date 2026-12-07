//! A SQL text box with line numbers, syntax colours and folding: the query editor and
//! the designer's trigger definitions. The caller puts it in a scroll area.
//!
//! A bracket or block comment over several lines gets a ⊟ marker in the gutter; a
//! click folds it to its first line (⊞ and a `⋯` badge) and another opens it again.
//! While folded, the `TextEdit` edits the shown text through `FoldedBuffer`, which
//! makes every change in the whole text. A change made elsewhere (Beautify, a
//! suggestion, Ctrl+/) opens every fold, since their places no longer fit.

mod folded_buffer;
mod gutter;
mod projection;
#[cfg(test)]
mod tests;

use std::hash::{Hash, Hasher};

use eframe::egui::text::{CCursor, CCursorRange, CharIndex};
use eframe::egui::text_edit::{TextEditOutput, TextEditState};
use eframe::egui::{self, Event, FontId, Id, TextBuffer, Ui};

use super::sql_layouter;
use crate::ui::theme::pal;
use crate::sql::fold_regions;
use folded_buffer::FoldedBuffer;
use projection::{line_starts, Folds, Projection};

const FONT_SIZE: f32 = 13.5;

pub struct CodeEditorOutput {
    /// Its `cursor_range` counts chars of the whole text, folded lines included.
    pub edit: TextEditOutput,
    view: Projection,
}

impl CodeEditorOutput {
    /// The char of `edit.galley` that shows whole-text char `full`.
    pub fn visible_index(&self, full: usize) -> usize {
        self.view.to_visible(full)
    }
}

/// An editor's folds between frames, and the text they were made for.
#[derive(Clone, Default)]
struct FoldMemory {
    folds: Folds,
    text_hash: u64,
}

/// Draws `text` with at least `min_lines` numbered lines.
pub fn code_editor(ui: &mut Ui, salt: impl Hash + std::fmt::Debug, text: &mut String, min_lines: usize) -> CodeEditorOutput {
    ui.horizontal_top(|ui| {
        let id = ui.make_persistent_id(egui::IdSalt::new(&salt));
        let mem_id = id.with("folds");
        let mut mem: FoldMemory = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
        if hash_of(text) != mem.text_hash && !mem.folds.is_empty() {
            mem.folds.clear();
            forget_undo(ui.ctx(), id);
        }
        let font = FontId::monospace(FONT_SIZE);
        let width = gutter::width(ui, &font, text.matches('\n').count() + 1 + min_lines);
        let left = ui.cursor().min.x;
        ui.add_space(width);
        // An unfocused `TextEdit` drops its selection, and a click on a right-click menu
        // entry takes the keyboard (egui hands it on the next frame).
        let refocus = ui.data_mut(|d| d.remove_temp::<bool>(id.with(REFOCUS))).unwrap_or(false);
        let menu_open = egui::Popup::is_id_open(ui.ctx(), id.with("popup"));
        if refocus || menu_open {
            ui.memory_mut(|m| m.request_focus(id));
        }
        // A click on the menu is a click elsewhere: the `TextEdit` lets go of the
        // keyboard and its selection, and gets the selection back here.
        let on_menu = menu_open && ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released());
        let kept = if on_menu { TextEditState::load(ui.ctx(), id) } else { selection_before_right_press(ui, id) };
        // Under the text: the band is placed once the cursor's row is known.
        let band = ui.painter().add(egui::Shape::Noop);
        let (mut edit, view, mut folds) = edit_text(ui, id, text, mem.folds, min_lines);
        if let Some(state) = kept.filter(|_| on_menu || edit.response.response.hovered()) {
            keep_selection(ui.ctx(), id, &mut edit, &view, state);
        }
        let starts = line_starts(text);
        let cursor = edit.state.cursor.char_range();
        let current = cursor.map(|r| line_of(&starts, view.to_full(r.primary.index.0)));
        paint_current_line(ui, band, &edit, cursor);
        let rect = egui::Rect::from_x_y_ranges(left..=left + width, edit.response.response.rect.y_range());
        let regions = fold_regions(text);
        let g = gutter::Gutter { rect, galley: &edit.galley, galley_pos: edit.galley_pos, lines: &view.lines, regions: &regions, starts: &starts, min_lines, font, current };
        if gutter::show(ui, id, &g, &mut folds) {
            forget_undo(ui.ctx(), id);
            edit.state.clear_undoer();
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(mem_id, FoldMemory { folds, text_hash: hash_of(text) }));
        CodeEditorOutput { edit, view }
    })
    .inner
}

/// The `TextEdit` on the whole text, or on what shows of it while something is folded.
fn edit_text(ui: &mut Ui, id: Id, text: &mut String, folds: Folds, min_lines: usize) -> (TextEditOutput, Projection, Folds) {
    if folds.is_empty() {
        let lines = text.matches('\n').count() + 1;
        return (show(ui, id, text, min_lines), Projection::plain(lines), folds);
    }
    let mut buf = FoldedBuffer::new(text, folds);
    take_clipboard(ui, id, &mut buf);
    let mut out = show(ui, id, &mut buf, min_lines);
    let FoldedBuffer { view, folds, folds_changed, .. } = buf;
    out.cursor_range = out.cursor_range.map(|r| CCursorRange::two(full_cursor(&view, r.secondary), full_cursor(&view, r.primary)));
    if folds_changed {
        // Its snapshots are of the text as it showed with the old folds.
        out.state.clear_undoer();
        out.state.clone().store(ui.ctx(), id);
    }
    (out, view, folds)
}

fn full_cursor(view: &Projection, c: CCursor) -> CCursor {
    CCursor { index: CharIndex(view.to_full(c.index.0)), ..c }
}

fn show(ui: &mut Ui, id: Id, text: &mut dyn TextBuffer, min_lines: usize) -> TextEditOutput {
    let mut layouter = sql_layouter;
    egui::TextEdit::multiline(text)
        .id(id)
        .font(FontId::monospace(FONT_SIZE))
        .code_editor()
        .frame(egui::Frame::NONE)
        .margin(egui::Margin { left: 6, right: 4, top: 2, bottom: 2 })
        .desired_width(f32::INFINITY)
        .desired_rows(min_lines)
        .lock_focus(true)
        .layouter(&mut layouter)
        .show(ui)
}

/// Copy and Cut over a fold take its hidden lines too; the `TextEdit` only has what shows.
fn take_clipboard(ui: &mut Ui, id: Id, buf: &mut FoldedBuffer) {
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    let Some(mut state) = TextEditState::load(ui.ctx(), id) else { return };
    let Some(r) = state.cursor.char_range().map(|r| r.as_sorted_char_range()) else { return };
    let (a, b) = (r.start.0, r.end.0);
    if !buf.view.spans_fold(a, b) {
        return;
    }
    let (copy, cut) = ui.input_mut(|i| {
        let found = |want: &Event| i.events.iter().any(|e| e == want);
        let got = (found(&Event::Copy), found(&Event::Cut));
        i.events.retain(|e| !matches!(e, Event::Copy | Event::Cut));
        got
    });
    if copy || cut {
        ui.ctx().copy_text(buf.full_slice(a, b));
    }
    if cut {
        buf.delete_char_range(CharIndex(a)..CharIndex(b));
        state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(a))));
        state.clear_undoer();
        state.store(ui.ctx(), id);
    }
}

/// The whole-text line holding char `full`; `starts` are the lines' (byte, char) starts.
pub(super) fn line_of(starts: &[(usize, usize)], full: usize) -> usize {
    starts.partition_point(|&(_, c)| c <= full).saturating_sub(1)
}

/// A soft band across the row the cursor is on when nothing is selected; it stays
/// after the editor loses the keyboard (Run, the results), so its place still shows.
/// `cursor` is in the shown text's chars.
fn paint_current_line(ui: &Ui, band: egui::layers::ShapeIdx, edit: &TextEditOutput, cursor: Option<CCursorRange>) {
    let resp = &edit.response.response;
    let Some(c) = cursor.filter(|r| r.is_empty()) else { return };
    let row = edit.galley.pos_from_cursor(c.primary).translate(edit.galley_pos.to_vec2());
    let right = resp.rect.right().max(ui.clip_rect().right());
    let rect = egui::Rect::from_x_y_ranges(resp.rect.left()..=right, row.y_range());
    ui.painter().set(band, egui::Shape::rect_filled(rect, 0.0, pal().faint_bg));
}

const REFOCUS: &str = "refocus";

/// Gives the editor `id` (its response's id) the keyboard back next frame, with its
/// selection: for a command picked from its right-click menu.
pub fn refocus(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id.with(REFOCUS), true));
    ctx.memory_mut(|m| m.request_focus(id));
}

/// The editor's state when a right press starts this frame over a selection: the
/// `TextEdit` moves its cursor on any press, which would drop what the context menu's
/// Cut and Copy work on.
fn selection_before_right_press(ui: &Ui, id: Id) -> Option<TextEditState> {
    if !ui.input(|i| i.pointer.secondary_pressed()) {
        return None;
    }
    TextEditState::load(ui.ctx(), id).filter(|s| s.cursor.char_range().is_some_and(|r| !r.is_empty()))
}

fn keep_selection(ctx: &egui::Context, id: Id, edit: &mut TextEditOutput, view: &Projection, state: TextEditState) {
    let range = state.cursor.char_range();
    state.clone().store(ctx, id);
    edit.state = state;
    edit.cursor_range = range.map(|r| CCursorRange::two(full_cursor(view, r.secondary), full_cursor(view, r.primary)));
    // This frame drew the moved cursor.
    ctx.request_repaint();
}

fn forget_undo(ctx: &egui::Context, id: Id) {
    if let Some(mut state) = TextEditState::load(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

fn hash_of(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}
