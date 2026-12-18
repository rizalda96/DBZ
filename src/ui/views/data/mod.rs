//! The table data tab: a filterable, sortable, editable grid with paging.

#[cfg(test)]
mod block_tests;
mod cell_drag;
mod cell_edit;
mod cell_editor;
mod cell_menu;
mod cell_pick;
mod field_values;
mod filter_state;
mod filter_view;
mod find_bar;
mod find_state;
mod footer;
mod form_calendar;
mod form_fields;
mod form_state;
mod form_view;
#[cfg(test)]
mod find_tests;
mod grid;
mod grid_keys;
#[cfg(test)]
mod grid_tests;
mod row_gutter;
mod row_pick;
mod state;
mod toolbar;
mod tsv;
mod value_dialog;

pub use state::{DataTab, RowState};

use eframe::egui::{self, Ui};

use crate::app::Act;
use crate::ui::theme::pal;

pub fn data_view(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    let editable = !t.is_view;
    let save_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
    toolbar::show(ui, t, editable, acts);
    footer::show(ui, t, editable, save_key, acts);
    egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().surface)).show(ui, |ui| body(ui, t, editable, acts));
    value_dialog::show(ui.ctx(), t);
}

fn body(ui: &mut Ui, t: &mut DataTab, editable: bool, acts: &mut Vec<Act>) {
    if let Some(e) = &t.error {
        ui.add_space(10.0);
        ui.colored_label(pal().err, format!("  {}", e));
        return;
    }
    if t.columns.is_empty() {
        ui.add_space(10.0);
        if t.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading data…");
            });
        }
        return;
    }
    if t.form {
        form_view::show(ui, t, editable);
    } else {
        grid::show(ui, t, editable, acts);
    }
}

/// Reloads the current page.
fn reload(t: &mut DataTab, acts: &mut Vec<Act>) {
    acts.push(Act::Send(t.cid, t.reload_req()));
}
