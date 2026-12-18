//! The form view: the shown record's fields one under another, name on the left and an
//! input that fits the column's type on the right: a tick box, a number box, a date with
//! a calendar, a list of choices, or text. Changes edit the row like the grid; Apply
//! saves it.

use eframe::egui::{self, RichText, Ui};

use super::form_fields::{bool_text, is_true, FieldKind};
use super::form_calendar::calendar_button;
use super::DataTab;
use crate::domain::Cell;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::pal;
use crate::ui::widgets::{context_menu, heal_scroll};

const NAME_WIDTH: f32 = 180.0;
const ROW_GAP: f32 = 4.0;
/// Long text gets a box this many rows tall.
const LONG_ROWS: usize = 3;
const NUMBER_WIDTH: f32 = 220.0;
const DATE_WIDTH: f32 = 260.0;

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, editable: bool) {
    let Some(r) = t.form_row() else {
        ui.add_space(10.0);
        ui.label(RichText::new("  No records").color(pal().muted));
        return;
    };
    let readonly = !editable || t.rows[r].deleted;
    heal_scroll(ui, ("dform", t.id));
    egui::ScrollArea::vertical().id_salt(("dform", t.id)).auto_shrink(false).show(ui, |ui| {
        ui.add_space(6.0);
        for c in 0..t.columns.len() {
            field(ui, t, (r, c), readonly);
            ui.add_space(ROW_GAP);
        }
    });
}

/// A field's input this frame: what it shows, and what the user changed it to.
struct Input<'a> {
    id: egui::Id,
    kind: &'a FieldKind,
    value: &'a Cell,
    readonly: bool,
    nullable: bool,
}

/// One field: its name (a key for key columns, accent when changed) and its input.
fn field(ui: &mut Ui, t: &mut DataTab, (r, c): (usize, usize), readonly: bool) {
    let name = t.columns[c].clone();
    let def = t.fields.iter().find(|f| f.name == name);
    let (key, nullable, kind) = (def.is_some_and(|f| f.key), !def.is_some_and(|f| f.not_null), t.column_kind(c));
    let readonly = readonly || kind == FieldKind::ReadOnly;
    let row = &t.rows[r];
    let changed = row.orig.as_ref().is_none_or(|o| o.get(c) != row.cur.get(c));
    let value = row.cur[c].clone();
    ui.horizontal_top(|ui| {
        ui.add_space(8.0);
        name_label(ui, &name, key, changed);
        let input = Input { id: ui.make_persistent_id(("dform_field", t.id, c)), kind: &kind, value: &value, readonly, nullable };
        let (resp, new) = match &kind {
            FieldKind::Bool => bool_input(ui, &input, t.kind),
            FieldKind::Choice(choices) => choice_input(ui, &input, choices),
            _ => text_input(ui, &input),
        };
        match new {
            Some(Some(text)) => t.set_field(r, c, text),
            Some(None) => t.set_null(r, c),
            None => {}
        }
        value_menu(&resp, t, (r, c), &input);
        if resp.gained_focus() || resp.clicked() {
            t.sel = Some((r, c));
        }
    });
}

fn name_label(ui: &mut Ui, name: &str, key: bool, changed: bool) {
    let (label, _) = ui.allocate_exact_size(egui::vec2(NAME_WIDTH, 22.0), egui::Sense::hover());
    let mut x = label.left();
    if key {
        icons::paint(ui.painter(), egui::Rect::from_min_size(egui::pos2(x, label.center().y - 7.0), egui::vec2(14.0, 14.0)), Icon::Key);
        x += 18.0;
    }
    let color = if changed { pal().accent } else { pal().text_dim };
    ui.painter().with_clip_rect(label).text(egui::pos2(x, label.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), color);
}

/// Text, numbers, dates and times. A number box keeps only what can become a number;
/// a date gets a calendar button. Read-only values can still be selected and copied.
fn text_input(ui: &mut Ui, f: &Input) -> (egui::Response, Option<Cell>) {
    let shown = f.value.clone().unwrap_or_default();
    let mut text = shown.clone();
    let mut fixed: &str = shown.as_str();
    let buffer: &mut dyn egui::TextBuffer = if f.readonly { &mut fixed } else { &mut text };
    let long = *f.kind == FieldKind::Long || shown.contains('\n');
    let edit = if long { egui::TextEdit::multiline(buffer).desired_rows(LONG_ROWS) } else { egui::TextEdit::singleline(buffer) };
    let full = (ui.available_width() - 12.0).max(120.0);
    let width = match f.kind {
        k if k.is_number() => NUMBER_WIDTH.min(full),
        FieldKind::Date | FieldKind::DateTime | FieldKind::Time => DATE_WIDTH.min(full),
        _ => full,
    };
    let mut edit = edit.id(f.id).desired_width(width).hint_text(if f.value.is_none() { "(Null)" } else { "" });
    if f.kind.is_number() {
        edit = edit.align(egui::Align2::RIGHT_CENTER).font(egui::TextStyle::Monospace);
    }
    let resp = ui.add(edit);
    let mut new = (resp.changed() && !f.readonly && f.kind.accepts(&text)).then(|| Some(text.clone()));
    if matches!(f.kind, FieldKind::Date | FieldKind::DateTime) && !f.readonly {
        if let Some(picked) = calendar_button(ui, f.id, &shown, f.kind) {
            new = Some(Some(picked));
        }
    }
    (resp, new)
}

/// A tick box; NULL shows unticked with "(Null)" beside it.
fn bool_input(ui: &mut Ui, f: &Input, kind: crate::domain::DbKind) -> (egui::Response, Option<Cell>) {
    let was = f.value.as_deref().map(is_true);
    let mut on = was.unwrap_or(false);
    let resp = ui.add_enabled(!f.readonly, egui::Checkbox::new(&mut on, ""));
    if f.value.is_none() {
        ui.label(RichText::new("(Null)").italics().color(pal().muted));
    }
    let new = (resp.changed() && Some(on) != was).then(|| Some(bool_text(kind, on).to_string()));
    (resp, new)
}

/// One of the column's values (and NULL when it may be NULL).
fn choice_input(ui: &mut Ui, f: &Input, choices: &[String]) -> (egui::Response, Option<Cell>) {
    let mut picked = None;
    let shown = f.value.clone().unwrap_or_else(|| "(Null)".into());
    let inner = ui.add_enabled_ui(!f.readonly, |ui| {
        egui::ComboBox::from_id_salt(f.id).selected_text(shown).width(DATE_WIDTH).show_ui(ui, |ui| {
            if f.nullable && ui.selectable_label(f.value.is_none(), "(Null)").clicked() {
                picked = Some(None);
            }
            for c in choices {
                if ui.selectable_label(f.value.as_deref() == Some(c.as_str()), c).clicked() {
                    picked = Some(Some(c.clone()));
                }
            }
        })
    });
    (inner.inner.response, picked.filter(|p| p != f.value))
}

/// Right-click on a value: Set to NULL, Copy.
fn value_menu(resp: &egui::Response, t: &mut DataTab, (r, c): (usize, usize), f: &Input) {
    context_menu(resp, |ui| {
        if ui.add_enabled(!f.readonly && f.nullable && f.value.is_some(), egui::Button::new("Set to NULL")).clicked() {
            t.set_null(r, c);
            ui.close();
        }
        if ui.button("Copy").clicked() {
            ui.ctx().copy_text(f.value.clone().unwrap_or_default());
            ui.close();
        }
    });
}
