//! Rows of New Database's forms: a label column and a value column of text boxes and
//! drop-downs.

use eframe::egui::{self, Ui};

use crate::ui::widgets::search_combo_iter;

/// Width of the label column.
const LABEL_WIDTH: f32 = 230.0;
/// Width of a value box.
pub(super) const FIELD_WIDTH: f32 = 300.0;
/// How a blank value of a fixed list shows: the server picks.
pub(super) const SERVER_DEFAULT: &str = "(default)";

/// A two-column grid; `id` keeps it apart from the other pages' grids.
pub(super) fn form(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([10.0, 6.0]).min_col_width(LABEL_WIDTH).show(ui, add);
}

/// "Database Name:" with focus on the first frame it shows.
pub(super) fn name_row(ui: &mut Ui, name: &mut String) {
    ui.label("Database Name:");
    let r = ui.add(egui::TextEdit::singleline(name).desired_width(FIELD_WIDTH));
    if name.is_empty() && !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
        r.request_focus();
    }
    ui.end_row();
}

/// An empty row, as the gap under the name.
pub(super) fn gap_row(ui: &mut Ui) {
    ui.label("");
    ui.end_row();
}

pub(super) fn text_row(ui: &mut Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(value).desired_width(FIELD_WIDTH));
    ui.end_row();
}

/// A searchable drop-down of the server's list; true when a value was picked.
pub(super) fn combo_row<'o>(ui: &mut Ui, label: &str, value: &mut String, options: impl IntoIterator<Item = &'o str>) -> bool {
    ui.label(label);
    let picked = search_combo_iter(ui, (("newdb", label), FIELD_WIDTH), value, options);
    ui.end_row();
    picked
}

/// A drop-down of a short fixed list; a blank value shows as `blank`.
pub(super) fn choice_combo<'o>(ui: &mut Ui, (salt, width, blank): (impl std::hash::Hash + std::fmt::Debug, f32, &str), value: &mut String, values: impl IntoIterator<Item = &'o str>) {
    let shown = if value.is_empty() { blank.to_string() } else { value.clone() };
    egui::ComboBox::from_id_salt(salt).selected_text(shown).width(width).show_ui(ui, |ui| {
        ui.selectable_value(value, String::new(), blank);
        for v in values {
            ui.selectable_value(value, v.to_string(), v);
        }
    });
}

/// A labelled [`choice_combo`] row.
pub(super) fn choice_row<'o>(ui: &mut Ui, label: &str, value: &mut String, values: impl IntoIterator<Item = &'o str>) {
    ui.label(label);
    choice_combo(ui, (("newdb", label), FIELD_WIDTH, SERVER_DEFAULT), value, values);
    ui.end_row();
}
