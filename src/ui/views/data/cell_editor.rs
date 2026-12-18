//! The editor of a data grid cell, fitted to the column's type: a text box, with a
//! calendar and clock or a list of values under it, or a larger box for long text. The
//! value gets a red border while its column can't hold it.

use eframe::egui::{self, EventFilter, Id, Key, KeyboardShortcut, Margin, Modifiers, Rect, Response, Stroke, TextEdit, Ui};

use super::cell_edit::CellEdit;
use super::cell_pick::Dir;
use super::form_calendar::{date_picker, show_month_of};
use super::form_fields::FieldKind;
use super::grid_keys::take_key;
use super::DataTab;
use crate::domain::{Cell, DbKind};
use crate::ui::theme::pal;

/// The editor sees every key itself instead of egui moving the keyboard elsewhere.
const ALL_KEYS: EventFilter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
const LONG_WIDTH: f32 = 420.0;
const LONG_ROWS: usize = 6;
const LIST_HEIGHT: f32 = 220.0;
const LIST_WIDTH: f32 = 140.0;

/// How the edit ends.
enum End {
    /// Confirmed; a single selected cell then moves on, if it does.
    Confirm(Option<Dir>),
    Fill,
    Cancel,
    /// The user went elsewhere.
    Leave,
}

/// What the column offers besides typing.
struct Choices {
    kind: FieldKind,
    db: DbKind,
    nullable: bool,
}

/// What the editor did this frame.
struct Drawn {
    resp: Response,
    /// The pointer is over the popup under the box, so the edit goes on.
    in_popup: bool,
    /// A value was picked that needs nothing more.
    picked: bool,
}

/// Draws the open editor in the cell `ui` fills, and ends the edit when asked to.
pub(super) fn show(ui: &mut Ui, t: &mut DataTab) {
    let rect = ui.max_rect();
    let Some(mut edit) = t.editing.take() else { return };
    let at = (edit.row, edit.col);
    let choices = Choices { kind: t.column_kind(edit.col), db: t.kind, nullable: t.may_be_null(at) };
    let id = Id::unique(("dgrid_cell", t.id, at));
    take_focus(ui, &mut edit, id);
    let key = if ui.memory(|m| m.has_focus(id)) { end_key(ui) } else { None };
    let long = choices.kind == FieldKind::Long || edit.text.contains('\n');
    let drawn = if long { long_box(ui, &mut edit, id) } else { line_box(ui, &mut edit, &choices, id) };
    let opening = edit.focus;
    t.editing = Some(edit);
    if t.edit_value().is_none() {
        ui.painter().rect_stroke(rect.shrink(1.0), 0.0, Stroke::new(1.5, pal().err), egui::StrokeKind::Inside);
    }
    let left = drawn.resp.lost_focus() && !opening;
    let end = match key {
        Some(key) => Some(key),
        None if drawn.picked => Some(End::Confirm(None)),
        None if left && drawn.in_popup => {
            ui.memory_mut(|m| m.request_focus(id));
            None
        }
        // Escape in the frame before the box had all the keys.
        None if left && ui.input(|i| i.key_pressed(Key::Escape)) => Some(End::Cancel),
        None => left.then_some(End::Leave),
    };
    if let Some(end) = end {
        finish(t, end);
    }
}

/// Ends the edit. A confirmed value the column can't hold keeps the editor open.
fn finish(t: &mut DataTab, end: End) {
    let fill = t.editing.as_ref().is_some_and(|e| e.fill);
    match end {
        End::Cancel => t.editing = None,
        End::Leave => {
            t.commit_edit();
            return;
        }
        End::Fill => {
            t.commit_fill();
        }
        End::Confirm(_) if fill => {
            t.commit_fill();
        }
        End::Confirm(dir) if t.edit_value().is_some() => {
            // A filled block stays selected.
            let onward = dir.filter(|_| !t.many_cells());
            t.commit_edit();
            if let Some(dir) = onward {
                t.move_sel(dir, false);
            }
        }
        End::Confirm(_) => {}
    }
    t.take_keys = t.editing.is_none();
}

/// Gives a just opened editor the keyboard, the cursor after its text. Asked again until
/// it holds: the first frame of a popup is invisible and can't have it.
fn take_focus(ui: &Ui, edit: &mut CellEdit, id: Id) {
    if !edit.focus {
        return;
    }
    if ui.memory(|m| m.has_focus(id) && m.had_focus_last_frame(id)) {
        edit.focus = false;
        return;
    }
    let mut state = egui::text_edit::TextEditState::default();
    let end = egui::text::CCursor::new(edit.text.chars().count());
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
    state.store(ui.ctx(), id);
    show_month_of(ui, month_id(id), &edit.text);
    ui.memory_mut(|m| m.request_focus(id));
    ui.ctx().request_repaint();
}

fn month_id(id: Id) -> Id {
    id.with("month")
}

/// The keys that end an edit, taken before the text box sees them.
fn end_key(ui: &Ui) -> Option<End> {
    let keys = [
        (Modifiers::COMMAND, Key::Enter, End::Fill),
        (Modifiers::NONE, Key::Enter, End::Confirm(Some(Dir::Down))),
        (Modifiers::NONE, Key::Tab, End::Confirm(Some(Dir::Right))),
        (Modifiers::SHIFT, Key::Tab, End::Confirm(Some(Dir::Left))),
        (Modifiers::NONE, Key::Escape, End::Cancel),
    ];
    keys.into_iter().find(|(mods, key, _)| take_key(ui, *mods, *key)).map(|(_, _, end)| end)
}

/// One line in the cell, with the column's picker under it.
fn line_box(ui: &mut Ui, edit: &mut CellEdit, choices: &Choices, id: Id) -> Drawn {
    let options = choices.kind.options(choices.db);
    if ui.memory(|m| m.has_focus(id)) {
        step_option(ui, edit, &options);
    }
    let before = edit.text.clone();
    let hint = if edit.null { "(Null)" } else { "" };
    let width = ui.max_rect().width() - 2.0;
    let resp = ui.add(TextEdit::singleline(&mut edit.text).id(id).desired_width(width).margin(Margin::symmetric(4, 1)).hint_text(hint).event_filter(ALL_KEYS));
    if resp.changed() {
        // A value that was no number to begin with may still be corrected.
        if !choices.kind.accepts(&edit.text) && choices.kind.accepts(&before) {
            edit.text = before;
        } else {
            edit.touched = true;
        }
        show_month_of(ui, month_id(id), &edit.text);
    }
    if options.is_empty() && !choices.kind.is_temporal() {
        return Drawn { resp, in_popup: false, picked: false };
    }
    let popup = egui::Popup::from_response(&resp).id(id.with("picker")).close_behavior(egui::PopupCloseBehavior::IgnoreClicks).show(|ui| {
        if choices.kind.is_temporal() {
            date_picker(ui, month_id(id), &edit.text, &choices.kind).map(|p| (Some(p.text), p.done))
        } else {
            option_list(ui, edit, &options, choices.nullable).map(|v| (v, true))
        }
    });
    let Some(popup) = popup else { return Drawn { resp, in_popup: false, picked: false } };
    let in_popup = over(ui, popup.response.rect);
    let picked = popup.inner.map(|(value, done)| {
        edit.set(value);
        done
    });
    Drawn { resp, in_popup, picked: picked == Some(true) }
}

fn over(ui: &Ui, rect: Rect) -> bool {
    ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| rect.contains(p))
}

/// Up and Down go through the values to pick from.
fn step_option(ui: &Ui, edit: &mut CellEdit, options: &[(String, String)]) {
    if options.is_empty() {
        return;
    }
    let down = take_key(ui, Modifiers::NONE, Key::ArrowDown);
    let up = take_key(ui, Modifiers::NONE, Key::ArrowUp);
    if down == up {
        return;
    }
    let last = options.len() - 1;
    let next = match options.iter().position(|(v, _)| *v == edit.text) {
        Some(i) if down => (i + 1).min(last),
        Some(i) => i.saturating_sub(1),
        None => 0,
    };
    edit.set(Some(options[next].0.clone()));
}

/// The values to pick from, NULL first where the cell may be NULL; the one clicked.
fn option_list(ui: &mut Ui, edit: &CellEdit, options: &[(String, String)], nullable: bool) -> Option<Cell> {
    ui.set_min_width(LIST_WIDTH);
    let layout = egui::Layout::top_down_justified(egui::Align::Min);
    egui::ScrollArea::vertical().max_height(LIST_HEIGHT).show(ui, |ui| ui.with_layout(layout, |ui| option_rows(ui, edit, options, nullable)).inner).inner
}

fn option_rows(ui: &mut Ui, edit: &CellEdit, options: &[(String, String)], nullable: bool) -> Option<Cell> {
    let is_null = edit.null && edit.text.is_empty();
    let mut picked = None;
    if nullable && ui.selectable_label(is_null, "(Null)").clicked() {
        picked = Some(None);
    }
    for (value, label) in options {
        if ui.selectable_label(!is_null && edit.text == *value, label.as_str()).clicked() {
            picked = Some(Some(value.clone()));
        }
    }
    picked
}

/// Long text: a box of several lines over the cell. Alt+Enter breaks the line.
fn long_box(ui: &Ui, edit: &mut CellEdit, id: Id) -> Drawn {
    let cell = ui.max_rect();
    let width = cell.width().max(LONG_WIDTH);
    let area = egui::Area::new(id.with("long")).order(egui::Order::Foreground).fixed_pos(cell.left_top());
    let shown = area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).inner_margin(2.0).show(ui, |ui| {
            ui.set_max_width(width);
            let text = TextEdit::multiline(&mut edit.text).id(id).desired_width(width).desired_rows(LONG_ROWS);
            egui::ScrollArea::vertical().max_height(LIST_HEIGHT).show(ui, |ui| ui.add(text.event_filter(ALL_KEYS).return_key(KeyboardShortcut::new(Modifiers::ALT, Key::Enter)))).inner
        })
        .inner
    });
    edit.touched |= shown.inner.changed();
    Drawn { resp: shown.inner, in_popup: over(ui, shown.response.rect), picked: false }
}
