//! The Log page: Start / Stop, Live or Record everything, which kinds to show, what is
//! not seen, and the events, newest first.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::log_state::RecState;
use super::state::MonitorTab;
use crate::app::Act;
use crate::domain::EventKind;
use crate::ui::icons::Icon;
use crate::ui::theme::pal;
use crate::ui::widgets::{result_grid, tool_btn, tool_sep, toolbar_frame, Sorting};

const FULL_TIP: &str = "Turns the server's own logging on until Stop, for every session: statements that finish between two reads, \
                        triggers and statements inside functions too. Changes server settings and needs admin rights.";

pub(super) fn toolbar(ui: &mut Ui, t: &mut MonitorTab, acts: &mut Vec<Act>) {
    toolbar_frame().show(ui, |ui| {
        ui.horizontal(|ui| controls(ui, t, acts));
        ui.horizontal(|ui| kinds(ui, t));
    });
    notes(ui, t);
}

pub(super) fn grid(ui: &mut Ui, t: &mut MonitorTab) {
    if let Some(col) = result_grid(ui, ("monitor_log", t.id), &t.log.shown, &mut t.log.grid_sel, Sorting::ByHeader(t.log.sort)) {
        t.log.sort_by(col);
    }
}

fn controls(ui: &mut Ui, t: &mut MonitorTab, acts: &mut Vec<Act>) {
    ui.spacing_mut().item_spacing.x = 6.0;
    let off = t.log.state == RecState::Off;
    if tool_btn(ui, Some(Icon::Run), "Start", off).on_hover_text("Show what runs on the server from now on").clicked() && off {
        acts.push(Act::RecordStart(t.id));
    }
    let can_stop = matches!(t.log.state, RecState::On { .. } | RecState::Lost);
    let stop = tool_btn(ui, Some(Icon::Discard), "Stop", can_stop).on_hover_text("Stop, put back what Start changed on the server, and empty the log");
    if stop.clicked() && can_stop {
        acts.push(Act::RecordStop(t.id));
    }
    if tool_btn(ui, Some(Icon::Delete), "Clear", true).on_hover_text("Empty the log; it goes on").clicked() {
        t.log.clear();
    }
    ui.add_enabled(off, egui::Checkbox::new(&mut t.log.full, "Record everything (admin)")).on_hover_text(FULL_TIP);
    tool_sep(ui);
    let search = egui::TextEdit::singleline(&mut t.log.search).hint_text("Search the log…").desired_width(220.0);
    if ui.add(search).changed() {
        t.log.apply_view();
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(t.log.status()).size(11.5).color(pal().muted));
    });
}

fn kinds(ui: &mut Ui, t: &mut MonitorTab) {
    ui.spacing_mut().item_spacing.x = 10.0;
    ui.label(RichText::new("Show").color(pal().text_dim));
    let mut changed = false;
    for (shown, kind) in t.log.show.iter_mut().zip(EventKind::ALL) {
        changed |= ui.checkbox(shown, kind.label()).changed();
    }
    if changed {
        t.log.apply_view();
    }
}

/// The error of the last request, then what the current mode does not see.
fn notes(ui: &mut Ui, t: &MonitorTab) {
    if let Some(e) = &t.log.error {
        ui.add_space(2.0);
        ui.label(RichText::new(format!("  {}", e)).small().color(pal().err));
    }
    for line in &t.log.warnings {
        ui.add_space(2.0);
        ui.label(RichText::new(format!("  {}", line)).small().color(pal().text_dim));
    }
}
