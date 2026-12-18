//! The result panel under the editor: Message and Summary tabs and one tab per result set.

use eframe::egui::{self, RichText, Stroke, Ui};

use super::{summary_view, QueryTab, SUMMARY_VIEW};
use crate::app::{Act, ObjRef};
use crate::transfer::ExportSource;
use crate::ui::theme::pal;
use crate::ui::widgets::{result_grid, Sorting};

/// The name INSERT statements use when a query result is exported as SQL.
const RESULT_TABLE: &str = "query_result";

pub(super) fn panel(ui: &mut Ui, t: &mut QueryTab, acts: &mut Vec<Act>) {
    egui::Panel::bottom(("qres", t.id))
        .resizable(true)
        .default_size(280.0)
        .min_size(80.0)
        .frame(egui::Frame::new().fill(pal().surface).stroke(Stroke::new(1.0, pal().border)))
        .show(ui, |ui| contents(ui, t, acts));
}

/// Message, Summary and one tab per result set, with the shown one under them.
pub(super) fn contents(ui: &mut Ui, t: &mut QueryTab, acts: &mut Vec<Act>) {
    tabs_bar(ui, t, acts);
    if t.view == 0 {
        message(ui, t);
    } else if t.view == SUMMARY_VIEW {
        summary_view::show(ui, t);
    } else if let Some(rs) = t.results.get(t.view - 1) {
        let sorted = t.sorted();
        if let Some(col) = result_grid(ui, ("qgrid", t.id, t.view), rs, &mut t.grid_sel, Sorting::ByHeader(sorted)) {
            t.sort_by(col);
        }
    }
}

fn tabs_bar(ui: &mut Ui, t: &mut QueryTab, acts: &mut Vec<Act>) {
    egui::Frame::new().fill(pal().header_bg).inner_margin(egui::Margin::symmetric(4, 2)).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.selectable_label(t.view == 0, "Message").clicked() {
                t.view = 0;
            }
            if ui.selectable_label(t.view == SUMMARY_VIEW, "Summary").clicked() {
                t.view = SUMMARY_VIEW;
            }
            result_tabs(ui, t);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                export_button(ui, t, acts);
                timing(ui, t);
            });
        });
    });
}

fn result_tabs(ui: &mut Ui, t: &mut QueryTab) {
    let with_rows = t.results.iter().enumerate().filter(|(_, r)| r.has_rows).map(|(i, _)| i).collect::<Vec<_>>();
    for (n, i) in with_rows.into_iter().enumerate() {
        if ui.selectable_label(t.view == i + 1, format!("Result {}", n + 1)).clicked() {
            t.view = i + 1;
            t.grid_sel = Default::default();
        }
    }
}

/// Exports the result set on screen, in the order it is shown.
fn export_button(ui: &mut Ui, t: &QueryTab, acts: &mut Vec<Act>) {
    let Some(rs) = t.view.checked_sub(1).and_then(|i| t.results.get(i)) else { return };
    if ui.small_button("Export…").on_hover_text("Export this result to a file").clicked() {
        acts.push(Act::ExportFrom(ObjRef::new(t.cid, &t.db, RESULT_TABLE), ExportSource::Rows(rs.clone())));
    }
}

fn timing(ui: &mut Ui, t: &QueryTab) {
    let Some(e) = t.elapsed else { return };
    let records = if t.result_view().is_some() { format!("   Records: {}", t.shown_rows()) } else { String::new() };
    ui.label(RichText::new(format!("Query time: {:.3}s{}", e.as_secs_f64(), records)).color(pal().muted));
}

fn message(ui: &mut Ui, t: &QueryTab) {
    let msg = t.message_text();
    let color = if t.error.is_some() { pal().err } else { pal().text };
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(msg).monospace().color(color)).selectable(true));
    });
}
