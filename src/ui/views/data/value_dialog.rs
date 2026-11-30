//! The dialog that sets a filter condition's value: the value (two for a range, one
//! per line for a list, SQL for Custom) and the values the column already holds.

use eframe::egui::{self, RichText, Stroke, Ui};

use super::filter_state::{Suggestions, ValueEdit};
use super::DataTab;
use crate::domain::{Arity, FilterOp};
use crate::ui::theme::pal;
use crate::ui::widgets::{buttons, win, Choice};

const LIST_HEIGHT: f32 = 180.0;
const WIDTH: f32 = 340.0;

pub(super) fn show(ctx: &egui::Context, t: &mut DataTab) {
    let Some(edit) = t.value_edit.as_mut() else { return };
    let title = if edit.op == FilterOp::Custom { "Custom Condition" } else { "Value" };
    let mut choice = Choice::None;
    win(title).show(ctx, |ui| {
        ui.set_width(WIDTH);
        value_fields(ui, edit);
        if edit.op != FilterOp::Custom {
            suggestions(ui, edit);
        }
        choice = buttons(ui, "OK", true);
    });
    match choice {
        Choice::Ok => t.close_value_edit(true),
        Choice::Cancel => t.close_value_edit(false),
        Choice::None => {}
    }
}

fn value_fields(ui: &mut Ui, e: &mut ValueEdit) {
    match (e.op, e.op.arity()) {
        (FilterOp::Custom, _) => {
            ui.label("A SQL condition, used as it is (e.g. price * qty > 100):");
            ui.add(egui::TextEdit::multiline(&mut e.text).code_editor().desired_rows(3).desired_width(f32::INFINITY));
        }
        (_, Arity::Two) => {
            labeled(ui, "From", &mut e.text);
            labeled(ui, "To", &mut e.text2);
        }
        (_, Arity::List) => {
            ui.label("One value per line:");
            ui.add(egui::TextEdit::multiline(&mut e.text).desired_rows(4).desired_width(f32::INFINITY));
        }
        _ => {
            ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(f32::INFINITY));
        }
    }
}

fn labeled(ui: &mut Ui, label: &str, text: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized([40.0, 20.0], egui::Label::new(label));
        ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
    });
}

/// "Suggested Values": tick one to use it (or add it to a list), then a search box.
fn suggestions(ui: &mut Ui, e: &mut ValueEdit) {
    ui.add_space(8.0);
    ui.label(RichText::new(format!("Suggested values of {}:", e.column)).color(pal().text_dim));
    let mut picked = None;
    egui::Frame::new().stroke(Stroke::new(1.0, pal().border)).inner_margin(4.0).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(LIST_HEIGHT).auto_shrink([false, true]).show(ui, |ui| match &e.suggestions {
            Suggestions::Loading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading…");
                });
            }
            Suggestions::Failed(err) => {
                ui.add(egui::Label::new(RichText::new(err).color(pal().err)).wrap());
            }
            Suggestions::Ready(_) => picked = value_list(ui, e),
        });
    });
    if let Some(v) = picked {
        e.pick(&v);
    }
    ui.add(egui::TextEdit::singleline(&mut e.search).hint_text("Search").desired_width(f32::INFINITY));
}

/// The suggested values matching the search; returns the one clicked.
fn value_list(ui: &mut Ui, e: &ValueEdit) -> Option<String> {
    let shown = e.shown();
    if shown.is_empty() {
        ui.label(RichText::new("No values").color(pal().muted));
    }
    let mut picked = None;
    for v in shown {
        let mut on = e.is_picked(&v);
        if ui.checkbox(&mut on, v.as_str()).clicked() {
            picked = Some(v);
        }
    }
    picked
}
