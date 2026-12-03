//! The General page of each server kind.

use eframe::egui::Ui;

use super::fields::{choice_row, combo_row, form, gap_row, name_row, text_row};
use crate::domain::{DbChoices, NewDatabase};
use crate::sql::RECOVERY_MODELS;

pub(super) fn pg(ui: &mut Ui, db: &mut NewDatabase, lists: &DbChoices) {
    form(ui, "newdb_pg", |ui| {
        name_row(ui, &mut db.name);
        gap_row(ui);
        combo_row(ui, "Owner:", &mut db.owner, lists.owners.iter().map(String::as_str));
        combo_row(ui, "Template:", &mut db.pg.template, lists.templates.iter().map(String::as_str));
        combo_row(ui, "Encoding:", &mut db.charset, lists.encodings.iter().map(String::as_str));
        text_row(ui, "Collation Order:", &mut db.collation);
        text_row(ui, "Character Classification:", &mut db.pg.ctype);
        combo_row(ui, "Tablespace:", &mut db.pg.tablespace, lists.tablespaces.iter().map(String::as_str));
        text_row(ui, "Connection Limit:", &mut db.pg.conn_limit);
    });
    ui.add_space(4.0);
    ui.checkbox(&mut db.pg.allow_conn, "Allow Connection");
    ui.checkbox(&mut db.pg.is_template, "Is Template");
}

/// Picking another character set drops a collation that isn't one of its own.
pub(super) fn mysql(ui: &mut Ui, db: &mut NewDatabase, lists: &DbChoices) {
    form(ui, "newdb_mysql", |ui| {
        name_row(ui, &mut db.name);
        gap_row(ui);
        let changed = combo_row(ui, "Character Set:", &mut db.charset, lists.charsets.iter().map(String::as_str));
        if changed && !lists.collations_for(&db.charset).any(|c| c == db.collation) {
            db.collation.clear();
        }
        combo_row(ui, "Collation:", &mut db.collation, lists.collations_for(&db.charset));
    });
}

pub(super) fn mssql(ui: &mut Ui, db: &mut NewDatabase, lists: &DbChoices) {
    form(ui, "newdb_mssql", |ui| {
        name_row(ui, &mut db.name);
        combo_row(ui, "Owner:", &mut db.owner, lists.owners.iter().map(String::as_str));
        combo_row(ui, "Collation:", &mut db.collation, lists.collations_for(""));
        choice_row(ui, "Recovery Model:", &mut db.mssql.recovery, RECOVERY_MODELS.iter().copied());
        choice_row(ui, "Compatibility Level:", &mut db.mssql.compat_level, lists.compat_levels.iter().map(String::as_str));
    });
}
