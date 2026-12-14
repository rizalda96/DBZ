//! Export, Import, Execute SQL File, SQL Server restore and Import Connections wizards.

use std::path::Path;

use eframe::egui::{self, RichText, Ui};

use crate::ui::widgets::{buttons, file_row, win, Choice};
use crate::app::Act;
use crate::shared::sanitize;
use crate::transfer::{ConnSource, ExportFormat, ExportOptions, ExportSource, ImportOptions};
use crate::worker::Req;

pub(super) fn export(ctx: &egui::Context, (cid, db): (u64, &str), opts: &mut ExportOptions, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Export Wizard").show(ctx, |ui| {
        export_heading(ui, opts);
        ui.add_space(6.0);
        ui.label("Format:");
        for f in ExportFormat::ALL {
            if ui.radio_value(&mut opts.format, f, f.label()).changed() {
                opts.path = Path::new(&opts.path).with_extension(f.ext()).to_string_lossy().to_string();
            }
        }
        if matches!(opts.source, ExportSource::Rows(_)) && opts.format == ExportFormat::Sql {
            ui.horizontal(|ui| {
                ui.label("Table name in the INSERT statements:");
                ui.text_edit_singleline(&mut opts.table);
            });
        }
        ui.add_space(6.0);
        ui.checkbox(&mut opts.header, "Include column titles");
        ui.add_space(6.0);
        ui.label("Save to:");
        let (label, ext) = (opts.format.label(), opts.format.ext());
        let fname = Path::new(&opts.path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        file_row(ui, &mut opts.path, "", || rfd::FileDialog::new().add_filter(label, &[ext]).set_file_name(fname).save_file());
        choice = buttons(ui, "Export", !opts.path.trim().is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::Status(format!("Exporting {}…", opts.subject())));
        acts.push(Act::Send(cid, Req::Export { db: db.to_string(), opts: opts.clone() }));
    }
    choice
}

/// What the wizard exports: a whole table, the filtered rows of one, or a query result.
fn export_heading(ui: &mut Ui, opts: &ExportOptions) {
    let text = match &opts.source {
        ExportSource::Table => format!("Export the data of \"{}\" to a file.", opts.table),
        ExportSource::Filtered { .. } => format!("Export the rows of \"{}\" that the current filter and sort show, from every page.", opts.table),
        ExportSource::Rows(rs) => format!("Export the {} record(s) of the query result to a file.", rs.rows.len()),
    };
    ui.label(RichText::new(text).strong());
    if let ExportSource::Filtered { filter, .. } = &opts.source {
        if !filter.trim().is_empty() {
            ui.label(RichText::new(format!("WHERE {}", filter.trim())).monospace());
        }
    }
}

pub(super) fn import(ctx: &egui::Context, (cid, db): (u64, &str), opts: &mut ImportOptions, tables: &[String], acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Import Wizard").show(ctx, |ui| {
        ui.label(RichText::new(format!("Import a CSV or text file into \"{}\".", db)).strong());
        ui.add_space(6.0);
        ui.label("Source file:");
        let before = opts.path.clone();
        file_row(ui, &mut opts.path, "Choose a file…", || rfd::FileDialog::new().add_filter("CSV / text", &["csv", "txt", "tsv"]).pick_file());
        if opts.path != before {
            guess_from_path(opts);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Field separator:");
            ui.radio_value(&mut opts.delim, ',', "Comma");
            ui.radio_value(&mut opts.delim, ';', "Semicolon");
            ui.radio_value(&mut opts.delim, '\t', "Tab");
        });
        ui.checkbox(&mut opts.header, "First row holds the field names");
        ui.add_space(6.0);
        target_table(ui, opts, tables);
        choice = buttons(ui, "Import", !opts.path.trim().is_empty() && !opts.table.trim().is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::Status(format!("Importing into {}…", opts.table)));
        let opts = ImportOptions { table: opts.table.trim().to_string(), ..opts.clone() };
        acts.push(Act::Send(cid, Req::Import { db: db.to_string(), opts }));
    }
    choice
}

/// A new table is named after the file; .tsv / .txt files are tab separated.
fn guess_from_path(opts: &mut ImportOptions) {
    let p = Path::new(&opts.path);
    if opts.create && opts.table.is_empty() {
        opts.table = p.file_stem().map(|s| sanitize(&s.to_string_lossy()).replace(' ', "_")).unwrap_or_default();
    }
    if p.extension().is_some_and(|e| e == "tsv" || e == "txt") {
        opts.delim = '\t';
    }
}

fn target_table(ui: &mut Ui, opts: &mut ImportOptions, tables: &[String]) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut opts.create, false, "Into an existing table");
        ui.radio_value(&mut opts.create, true, "Into a new table");
    });
    if opts.create {
        ui.horizontal(|ui| {
            ui.label("New table name:");
            ui.add(egui::TextEdit::singleline(&mut opts.table).desired_width(220.0));
        });
        return;
    }
    let shown = if opts.table.is_empty() { "(choose)".to_string() } else { opts.table.clone() };
    egui::ComboBox::from_label("Target table").selected_text(shown).show_ui(ui, |ui| {
        for t in tables {
            ui.selectable_value(&mut opts.table, t.clone(), t);
        }
    });
}

pub(super) fn run_file(ctx: &egui::Context, (cid, db): (u64, &str), path: &mut String, cont: &mut bool, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Execute SQL File").show(ctx, |ui| {
        ui.label(format!("Run every statement of a .sql file in \"{}\".", db));
        ui.add_space(6.0);
        file_row(ui, path, "Choose a file…", || rfd::FileDialog::new().add_filter("SQL file", &["sql", "txt"]).pick_file());
        ui.checkbox(cont, "Continue on error");
        choice = buttons(ui, "Start", !path.trim().is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::Status("Running SQL file…".into()));
        acts.push(Act::Send(cid, Req::RunFile { db: db.to_string(), path: path.clone(), continue_on_error: *cont }));
    }
    choice
}

/// The path of a SQL Server backup to restore. A file picked here works when the server
/// runs on this computer (DBZ hands the server a copy it may read); for a server
/// elsewhere the path is on that server's computer.
pub(super) fn server_restore(ctx: &egui::Context, (cid, db): (u64, &str), path: &mut String, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Restore Backup File").show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.label(RichText::new(format!("Replace \"{}\" with a SQL Server backup (.bak).", db)).strong());
        ui.add_space(6.0);
        file_row(ui, path, "shop.bak", || rfd::FileDialog::new().set_title("Restore Backup File").add_filter("SQL Server backup", &["bak"]).add_filter("All files", &["*"]).pick_file());
        ui.add_space(4.0);
        let where_ = "For a SQL Server on this computer, pick any .bak (for example one dumped from another server). For a server on another computer, give a path on that computer; a file name alone means its backup folder.";
        ui.add(egui::Label::new(RichText::new(where_).weak()).wrap());
        choice = buttons(ui, "Restore…", !path.trim().is_empty());
    });
    if choice == Choice::Ok {
        acts.push(Act::RestoreArchiveFrom(cid, db.to_string(), path.trim().to_string()));
    }
    choice
}

pub(super) fn import_conns(ctx: &egui::Context, source: &mut ConnSource, path: &mut String, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("Import Connections").show(ctx, |ui| {
        ui.set_max_width(380.0);
        ui.label(RichText::new("Add the saved connections of another tool, passwords included.").strong());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for s in ConnSource::ALL {
                if ui.radio_value(source, s, s.importer().label()).changed() {
                    path.clear();
                }
            }
        });
        let importer = source.importer();
        ui.add_space(6.0);
        ui.label(RichText::new(importer.hint()).weak());
        ui.add_space(4.0);
        let (name, exts) = importer.filter();
        file_row(ui, path, "(default location)", || rfd::FileDialog::new().add_filter(name, exts).add_filter("All files", &["*"]).pick_file());
        choice = buttons(ui, "Import", true);
    });
    if choice == Choice::Ok {
        acts.push(Act::ImportConns(*source, path.clone()));
    }
    choice
}
