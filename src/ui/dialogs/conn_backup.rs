//! Backup Connections and Restore Connections: the file and the passphrase.

use eframe::egui::{self, RichText, Ui};

use crate::app::Act;
use crate::transfer::{BACKUP_EXTENSION, MIN_PASSPHRASE};
use crate::ui::widgets::{buttons, file_row, win, Choice};

const FILTER: &str = "DBZ connection backup";

pub(super) fn backup(ctx: &egui::Context, path: &mut String, (pass, again): (&mut String, &mut String), acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Backup Connections").show(ctx, |ui| {
        ui.set_max_width(400.0);
        ui.label(RichText::new("Every connection, with its saved password, in one file locked by a passphrase.").strong());
        ui.add_space(6.0);
        let name = std::path::Path::new(path.as_str()).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        file_row(ui, path, "Backup file", || rfd::FileDialog::new().set_title("Backup Connections").add_filter(FILTER, &[BACKUP_EXTENSION]).set_file_name(name).save_file());
        ui.add_space(4.0);
        passphrase_row(ui, "Passphrase", pass);
        passphrase_row(ui, "Again", again);
        let problem = if pass.chars().count() < MIN_PASSPHRASE {
            Some(format!("At least {} characters.", MIN_PASSPHRASE))
        } else if pass != again {
            Some("The two passphrases differ.".to_string())
        } else {
            None
        };
        ui.label(RichText::new(problem.as_deref().unwrap_or(" ")).weak());
        ui.add(egui::Label::new(RichText::new("Without the passphrase the file can't be opened, not even by DBZ.").weak()).wrap());
        choice = buttons(ui, "Back Up", problem.is_none() && !path.trim().is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::BackupConns { path: path.trim().to_string(), passphrase: pass.clone() });
    }
    choice
}

pub(super) fn restore(ctx: &egui::Context, path: &mut String, pass: &mut String, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Restore Connections").show(ctx, |ui| {
        ui.set_max_width(400.0);
        ui.label(RichText::new("Add the connections of a DBZ backup. Ones already in the list are left as they are.").strong());
        ui.add_space(6.0);
        file_row(ui, path, "Backup file", || rfd::FileDialog::new().set_title("Restore Connections").add_filter(FILTER, &[BACKUP_EXTENSION]).add_filter("All files", &["*"]).pick_file());
        ui.add_space(4.0);
        passphrase_row(ui, "Passphrase", pass);
        choice = buttons(ui, "Restore", !path.trim().is_empty() && !pass.is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::RestoreConns { path: path.trim().to_string(), passphrase: pass.clone() });
    }
    choice
}

/// A label and a hidden text field.
fn passphrase_row(ui: &mut Ui, label: &str, text: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized([80.0, 20.0], egui::Label::new(label));
        ui.add(egui::TextEdit::singleline(text).password(true).desired_width(260.0));
    });
}
