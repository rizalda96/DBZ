//! The Sessions page: the server's sessions and the statement each runs or ran last.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::state::{MonitorTab, INTERVALS};
use crate::ui::icons::Icon;
use crate::ui::theme::pal;
use crate::ui::widgets::{result_grid, tool_btn, tool_sep, toolbar_frame, Sorting};

pub(super) fn toolbar(ui: &mut Ui, t: &mut MonitorTab) {
    toolbar_frame().show(ui, |ui| {
        ui.horizontal(|ui| controls(ui, t));
    });
    if let Some(e) = &t.error {
        ui.add_space(4.0);
        ui.colored_label(pal().err, format!("  {}", e));
    }
}

pub(super) fn grid(ui: &mut Ui, t: &mut MonitorTab) {
    if let Some(col) = result_grid(ui, ("monitor", t.id), &t.shown, &mut t.grid_sel, Sorting::ByHeader(t.sort)) {
        t.sort_by(col);
    }
}

fn controls(ui: &mut Ui, t: &mut MonitorTab) {
    ui.spacing_mut().item_spacing.x = 6.0;
    if tool_btn(ui, Some(Icon::Refresh), "Refresh", true).on_hover_text("Refresh (F5)").clicked() {
        t.refresh_now();
    }
    tool_sep(ui);
    ui.label("Auto refresh");
    let label = |every: Option<u64>| every.map_or("Off".to_string(), |s| format!("{} s", s));
    egui::ComboBox::from_id_salt(("monitor_every", t.id)).width(64.0).selected_text(label(t.every)).show_ui(ui, |ui| {
        for every in INTERVALS {
            ui.selectable_value(&mut t.every, every, label(every));
        }
    });
    let tip = "Leave out sessions with no statement to show. A session that ran a query and is idle now still shows it.";
    if ui.checkbox(&mut t.hide_empty, "Hide empty").on_hover_text(tip).changed() {
        t.refresh_now();
    }
    tool_sep(ui);
    let search = egui::TextEdit::singleline(&mut t.filter).hint_text("Search user, database, query…").desired_width(220.0);
    if ui.add(search).changed() {
        t.apply_view();
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(t.status()).size(11.5).color(pal().muted));
    });
}
