//! The New / Edit Connection window.

use eframe::egui::{self, vec2, RichText, Sense, Ui};

use super::conn_auth::{login_rows, uses_password};
use super::conn_kind;
use crate::ui::widgets::win;
use crate::app::{Act, ConnDialog};
use crate::domain::{ConnConfig, DbKind};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{kind_color, pal};

const PAGES: [&str; 2] = ["General", "Advanced"];

pub(super) fn show(ctx: &egui::Context, d: &mut ConnDialog, acts: &mut Vec<Act>) {
    let title = if d.editing.is_some() { "Edit Connection" } else { "New Connection" };
    win(title).show(ctx, |ui| {
        ui.set_width(500.0);
        if d.choosing_kind {
            return conn_kind::show(ui, d, acts);
        }
        ui.horizontal(|ui| {
            for (i, l) in PAGES.iter().enumerate() {
                if ui.selectable_label(d.page == i, *l).clicked() {
                    d.page = i;
                }
            }
        });
        ui.separator();
        kind_header(ui, d.cfg.kind);
        ui.add_space(8.0);
        egui::Grid::new("conn_grid").num_columns(2).spacing([12.0, 8.0]).min_col_width(130.0).show(ui, |ui| {
            if d.page == 0 {
                general_page(ui, &mut d.cfg);
            } else {
                advanced_page(ui, &mut d.cfg);
            }
        });
        if !d.cfg.save_password && uses_password(&d.cfg) {
            ui.label(RichText::new("It will be kept only until the app closes.").color(pal().muted).size(12.0));
        }
        ui.add_space(8.0);
        test_result(ui, d);
        ui.separator();
        footer(ui, d, acts);
    });
}

fn kind_header(ui: &mut Ui, kind: DbKind) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        icons::paint(ui.painter(), r, Icon::Conn { color: kind_color(kind), open: true });
        ui.add_space(8.0);
        ui.label(RichText::new(kind.label()).size(16.0).strong());
    });
}

fn general_page(ui: &mut Ui, cfg: &mut ConnConfig) {
    ui.label("Connection Name:");
    ui.add(egui::TextEdit::singleline(&mut cfg.name).desired_width(300.0).hint_text("e.g. Production DB"));
    ui.end_row();
    server_fields(ui, cfg);
}

fn server_fields(ui: &mut Ui, cfg: &mut ConnConfig) {
    ui.label("Host:");
    ui.add(egui::TextEdit::singleline(&mut cfg.host).desired_width(300.0).hint_text("e.g. 103.30.147.42 or db.example.com"));
    ui.end_row();
    ui.label("Port:");
    number_field(ui, &mut cfg.port);
    ui.end_row();
    login_rows(ui, cfg);
    if cfg.kind == DbKind::SqlServer {
        sql_server_fields(ui, cfg);
    }
}

/// A named instance goes in the host (`server\SQLEXPRESS`); the connection is always
/// encrypted, and self-signed certificates need the user's say-so.
fn sql_server_fields(ui: &mut Ui, cfg: &mut ConnConfig) {
    ui.label("");
    ui.label(RichText::new("Named instance: write it after the host, e.g. localhost\\SQLEXPRESS (the port is then ignored).").color(pal().muted).size(12.0));
    ui.end_row();
    ui.label("");
    ui.checkbox(&mut cfg.trust_cert, "Trust server certificate").on_hover_text("Accept a self-signed certificate. Only tick this for servers you know.");
    ui.end_row();
}

/// A small text box for a number; text that doesn't parse leaves the value unchanged.
fn number_field<T: std::str::FromStr + ToString + Copy>(ui: &mut Ui, value: &mut T) {
    let mut text = value.to_string();
    if ui.add(egui::TextEdit::singleline(&mut text).desired_width(80.0)).changed() {
        *value = text.trim().parse().unwrap_or(*value);
    }
}

fn advanced_page(ui: &mut Ui, cfg: &mut ConnConfig) {
    ui.label("Initial Database:");
    let hint = if cfg.kind == DbKind::PostgreSql { "postgres" } else { "(none)" };
    ui.add(egui::TextEdit::singleline(&mut cfg.initial_db).desired_width(300.0).hint_text(hint));
    ui.end_row();
    ui.label("Connect Timeout (s):");
    number_field(ui, &mut cfg.connect_timeout);
    ui.end_row();
}

fn test_result(ui: &mut Ui, d: &ConnDialog) {
    match &d.test {
        Some(Ok(m)) => {
            ui.colored_label(pal().ok, format!("Success: {}", m));
        }
        Some(Err(e)) => {
            ui.add(egui::Label::new(RichText::new(format!("Failed: {}", e)).color(pal().err)).wrap());
        }
        None if d.test_id.is_some() => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Testing…");
            });
        }
        None => {}
    }
}

fn footer(ui: &mut Ui, d: &mut ConnDialog, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if ui.button("Test Connection").clicked() && filled_in(d) {
            acts.push(Act::TestConn(d.cfg.clone()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Cancel").clicked() {
                acts.push(Act::CloseConnDialog);
            }
            if ui.button(RichText::new("   OK   ").strong()).clicked() && filled_in(d) {
                acts.push(Act::SaveConn { editing: d.editing, cfg: d.cfg.clone() });
            }
            if d.editing.is_none() && ui.button("Back").clicked() {
                d.choosing_kind = true;
                d.test = None;
            }
        });
    });
}

/// Whether the form can connect; if not, says what is missing where a test result goes.
fn filled_in(d: &mut ConnDialog) -> bool {
    let missing = d.cfg.missing();
    if let Some(what) = missing {
        d.test = Some(Err(what.into()));
    }
    missing.is_none()
}
