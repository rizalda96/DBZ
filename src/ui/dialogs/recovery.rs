//! The Recovery window at start: the unsaved queries the last run left, each with a
//! tick. OK reopens the ticked ones; Cancel discards them all.

use eframe::egui::{self, RichText, Stroke, Ui};
use egui_extras::{Column, TableBuilder};

use crate::app::{Act, RecoveryEntry};
use crate::ui::theme::pal;
use crate::ui::widgets::{buttons, win, Choice};

const HEADERS: [&str; 6] = ["Name", "Type", "Connection Type", "Connection", "Database", "Schema"];
/// How much of the query its row's tooltip shows.
const PREVIEW_CHARS: usize = 400;

pub(super) fn show(ctx: &egui::Context, entries: &mut [(bool, RecoveryEntry)], acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Recovery").show(ctx, |ui| {
        ui.set_width(760.0);
        ui.label("Autosaved queries found. Would you like to recover them?");
        ui.add_space(8.0);
        egui::Frame::new().fill(pal().surface).stroke(Stroke::new(1.0, pal().border)).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_height(220.0);
            table(ui, entries);
        });
        choice = buttons(ui, "OK", true);
    });
    match choice {
        Choice::Ok => acts.push(Act::Recover(entries.iter().filter(|(on, _)| *on).map(|(_, e)| e.clone()).collect())),
        Choice::Cancel => acts.push(Act::Recover(vec![])),
        Choice::None => {}
    }
    choice
}

fn table(ui: &mut Ui, entries: &mut [(bool, RecoveryEntry)]) {
    TableBuilder::new(ui)
        .id_salt("recovery_list")
        .striped(true)
        .resizable(true)
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(190.0).at_least(80.0).clip(true))
        .column(Column::initial(70.0).clip(true))
        .column(Column::initial(115.0).clip(true))
        .columns(Column::initial(120.0).clip(true), 2)
        .column(Column::remainder().clip(true))
        .header(24.0, |mut h| {
            for name in HEADERS {
                h.col(|ui| {
                    ui.label(RichText::new(name).strong());
                });
            }
        })
        .body(|body| {
            body.rows(24.0, entries.len(), |mut row| {
                let (on, e) = &mut entries[row.index()];
                row.col(|ui| {
                    ui.checkbox(on, &e.title).on_hover_text(preview(&e.sql));
                });
                let cells = ["Query", e.kind.label(), e.conn.as_str(), e.db.as_str(), e.schema.as_str()];
                for text in cells {
                    row.col(|ui| {
                        ui.label(text);
                    });
                }
            });
        });
}

fn preview(sql: &str) -> String {
    let mut text: String = sql.chars().take(PREVIEW_CHARS).collect();
    if sql.chars().nth(PREVIEW_CHARS).is_some() {
        text.push('…');
    }
    text
}
