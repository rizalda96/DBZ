//! The Summary tab under the editor: how many statements ran and failed, when the run
//! started and ended, and a grid of each statement with its message and time.

use std::time::Duration;

use eframe::egui::{self, vec2, Color32, RichText, Ui};
use egui_extras::{Column, TableBuilder};

use super::QueryTab;
use crate::domain::{ScriptRun, StatementRun};
use crate::shared::fmt_local;
use crate::ui::theme::pal;
use crate::ui::widgets::{cell_lines, header_cell};

const ROW_HEIGHT: f32 = 22.0;
/// One line of the totals above the grid.
const LINE: f32 = 18.0;
const MESSAGE_WIDTH: f32 = 330.0;
const TIME_WIDTH: f32 = 95.0;
/// Longest piece of a statement shown in its row (the rest is on hover).
const QUERY_CHARS: usize = 300;

/// (label, value, value color) of one line of the totals.
type Total = (&'static str, String, Color32);

pub(super) fn show(ui: &mut Ui, t: &mut QueryTab) {
    let Some(run) = &t.summary else {
        ui.add_space(6.0);
        ui.label(RichText::new("  Run a query to see its summary.").color(pal().muted));
        return;
    };
    egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 10 }).show(ui, |ui| totals(ui, run, &mut t.errors_only));
    let rows: Vec<&StatementRun> = run.statements.iter().filter(|s| s.failed || !t.errors_only).collect();
    statements(ui, t.id, &rows);
}

/// Counts, then times, then "Show Errors Only" on the right, in a block of three
/// lines; its fixed height leaves the rest of the panel to the grid.
fn totals(ui: &mut Ui, run: &ScriptRun, errors_only: &mut bool) {
    let (text, dim) = (pal().text, pal().text_dim);
    let err = if run.errors() > 0 { pal().err } else { text };
    let counts: [Total; 3] = [("Processed Query:", run.statements.len().to_string(), text), ("Success:", run.succeeded().to_string(), text), ("Error:", run.errors().to_string(), err)];
    let times: [Total; 3] = [("Start Time:", fmt_local(run.started), text), ("End Time:", fmt_local(run.started + run.elapsed), text), ("Elapsed Time:", secs(run.elapsed), text)];
    let size = vec2(ui.available_width(), 3.0 * LINE);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
        ui.set_min_size(size);
        lines(ui, "qsummary_counts", &counts, dim);
        ui.add_space(70.0);
        lines(ui, "qsummary_times", &times, dim);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| ui.checkbox(errors_only, "Show Errors Only"));
    });
}

fn lines(ui: &mut Ui, id: &str, rows: &[Total], label_color: Color32) {
    egui::Grid::new(id).num_columns(2).spacing([14.0, 0.0]).min_row_height(LINE).show(ui, |ui| {
        for (label, value, color) in rows {
            ui.label(RichText::new(*label).color(label_color));
            ui.label(RichText::new(value).color(*color));
            ui.end_row();
        }
    });
}

fn statements(ui: &mut Ui, tab: u64, rows: &[&StatementRun]) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    TableBuilder::new(ui)
        .id_salt(("qsummary", tab))
        .striped(true)
        .resizable(true)
        .auto_shrink(false)
        .min_scrolled_height(0.0)
        .max_scroll_height(f32::INFINITY)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::remainder().at_least(200.0).clip(true))
        .column(Column::initial(MESSAGE_WIDTH).at_least(80.0).clip(true))
        .column(Column::initial(TIME_WIDTH).at_least(60.0).clip(true))
        .header(ROW_HEIGHT, |mut h| {
            for name in ["Query", "Message", "Query Time"] {
                h.col(|ui| {
                    header_cell(ui);
                    ui.add_space(6.0);
                    ui.label(RichText::new(name).strong());
                });
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                let s = rows[row.index()];
                let color = if s.failed { pal().err } else { pal().text };
                row.col(|ui| cell(ui, &s.statement, pal().text));
                row.col(|ui| cell(ui, &s.message, color));
                row.col(|ui| cell(ui, &secs(s.elapsed), pal().text));
            });
        });
}

/// One grid cell: borders, then the text on one line; all of it on hover.
fn cell(ui: &mut Ui, text: &str, color: Color32) {
    cell_lines(ui, ui.max_rect());
    ui.add_space(6.0);
    let label = ui.add(egui::Label::new(RichText::new(one_line(text)).color(color)).truncate());
    if text.len() > QUERY_CHARS || text.contains('\n') {
        label.on_hover_text(text);
    }
}

/// The text on one line, cut to [`QUERY_CHARS`].
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(QUERY_CHARS).collect()
}

fn secs(d: Duration) -> String {
    format!("{:.3}s", d.as_secs_f64())
}
