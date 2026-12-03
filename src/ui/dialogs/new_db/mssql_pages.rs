//! SQL Server's Filegroups, Files and Advanced pages.

use eframe::egui::{self, RichText, Ui};

use super::fields::{choice_combo, form, SERVER_DEFAULT};
use crate::domain::{DbChoices, DbFile, Filegroup, FilegroupKind, MssqlDatabase, PRIMARY_FILEGROUP};
use crate::sql::{CONTAINMENTS, DB_SETTINGS};
use crate::ui::theme::pal;

/// Widths of the file grid's boxes.
const NAME_W: f32 = 120.0;
const GROUP_W: f32 = 110.0;
const SIZE_W: f32 = 64.0;
const PATH_W: f32 = 210.0;
const FILE_W: f32 = 130.0;
const SETTING_W: f32 = 200.0;

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(pal().muted)).wrap());
}

/// "×" at the end of a row; true when clicked.
fn remove(ui: &mut Ui) -> bool {
    ui.small_button("×").on_hover_text("Remove").clicked()
}

pub(super) fn filegroups(ui: &mut Ui, m: &mut MssqlDatabase) {
    if ui.button("+ Add Filegroup").clicked() {
        m.filegroups.push(Filegroup { name: format!("FG{}", m.filegroups.len() + 1), ..Default::default() });
    }
    note(ui, "PRIMARY always exists. Put files in a filegroup on the Files page; one without files is added after the database is made.");
    ui.add_space(4.0);
    let mut gone = None;
    let mut made_default = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("newdb_fg").num_columns(4).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Name", "Type", "Default", ""] {
                ui.label(RichText::new(h).color(pal().text_dim));
            }
            ui.end_row();
            for (i, g) in m.filegroups.iter_mut().enumerate() {
                let (defaulted, removed) = group_row(ui, i, g);
                made_default = made_default.or(defaulted.then_some(i));
                gone = gone.or(removed.then_some(i));
                ui.end_row();
            }
        });
    });
    // One default filegroup at most.
    if let Some(d) = made_default {
        m.filegroups.iter_mut().enumerate().filter(|(i, _)| *i != d).for_each(|(_, g)| g.default = false);
    }
    if let Some(i) = gone {
        m.filegroups.remove(i);
    }
}

/// One filegroup's boxes; (it was just made the default, its × was clicked).
fn group_row(ui: &mut Ui, i: usize, g: &mut Filegroup) -> (bool, bool) {
    ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(200.0));
    egui::ComboBox::from_id_salt(("newdb_fg_kind", i)).selected_text(g.kind.label()).width(200.0).show_ui(ui, |ui| {
        for k in FilegroupKind::ALL {
            ui.selectable_value(&mut g.kind, k, k.label());
        }
    });
    let defaulted = ui.checkbox(&mut g.default, "").on_hover_text("Where new tables go unless they name a filegroup").changed() && g.default;
    (defaulted, remove(ui))
}

pub(super) fn files(ui: &mut Ui, db_name: &str, m: &mut MssqlDatabase, lists: &DbChoices) {
    ui.horizontal(|ui| {
        if ui.button("+ Add Data File").clicked() {
            m.add_file(db_name, false, (&lists.data_path, &lists.log_path));
        }
        if ui.button("+ Add Log File").clicked() {
            m.add_file(db_name, true, (&lists.data_path, &lists.log_path));
        }
    });
    if m.files.is_empty() {
        note(ui, "No files listed: SQL Server makes the data and log files in its default folders.");
        return;
    }
    note(ui, "Sizes in MB unless a unit is given (KB, GB, TB; % for growth). A blank box leaves the server's default.");
    ui.add_space(4.0);
    let groups: Vec<String> = m.filegroups.iter().map(|g| g.name.trim().to_string()).filter(|n| !n.is_empty()).collect();
    let mut gone = None;
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("newdb_files").num_columns(9).spacing([6.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Logical Name", "Type", "Filegroup", "Initial Size", "Growth", "Max Size", "Folder", "File Name", ""] {
                ui.label(RichText::new(h).color(pal().text_dim));
            }
            ui.end_row();
            for (i, f) in m.files.iter_mut().enumerate() {
                if file_row(ui, i, f, &groups) {
                    gone = Some(i);
                }
                ui.end_row();
            }
        });
    });
    if let Some(i) = gone {
        m.files.remove(i);
    }
}

/// One file's boxes; true when its × was clicked.
fn file_row(ui: &mut Ui, i: usize, f: &mut DbFile, groups: &[String]) -> bool {
    let boxed = |ui: &mut Ui, text: &mut String, width: f32, hint: &str| {
        ui.add(egui::TextEdit::singleline(text).desired_width(width).hint_text(hint));
    };
    boxed(ui, &mut f.name, NAME_W, "");
    ui.label(if f.log { "Log" } else { "Data" });
    if f.log {
        ui.label(RichText::new("—").color(pal().muted));
    } else {
        choice_combo(ui, (("newdb_file_fg", i), GROUP_W, PRIMARY_FILEGROUP), &mut f.filegroup, groups.iter().map(String::as_str));
    }
    boxed(ui, &mut f.size, SIZE_W, "MB");
    boxed(ui, &mut f.growth, SIZE_W, "64MB, 10%");
    boxed(ui, &mut f.max_size, SIZE_W + 16.0, "UNLIMITED");
    boxed(ui, &mut f.path, PATH_W, "folder on the server");
    boxed(ui, &mut f.file_name, FILE_W, "");
    remove(ui)
}

pub(super) fn advanced(ui: &mut Ui, m: &mut MssqlDatabase) {
    note(ui, "Options left at (default) keep what the server gives a new database.");
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        form(ui, "newdb_advanced", |ui| {
            ui.label("Containment:");
            choice_combo(ui, ("newdb_containment", SETTING_W, SERVER_DEFAULT), &mut m.containment, CONTAINMENTS.iter().copied());
            ui.end_row();
            for s in DB_SETTINGS {
                let mut value = m.setting(s.key).to_string();
                ui.label(format!("{}:", s.label));
                choice_combo(ui, (("newdb_setting", s.key), SETTING_W, SERVER_DEFAULT), &mut value, s.values.iter().copied());
                ui.end_row();
                if value != m.setting(s.key) {
                    m.set_setting(s.key, &value);
                }
            }
        });
    });
}
