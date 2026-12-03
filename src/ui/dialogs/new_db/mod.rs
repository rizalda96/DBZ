//! New Database: a tabbed window whose pages follow the server. PostgreSQL has
//! General, Extensions, Comment and SQL Preview; MySQL General and SQL Preview; SQL
//! Server General, Filegroups, Files, Advanced, Comment and SQL Preview.

mod extensions;
mod fields;
mod general;
mod mssql_pages;

use eframe::egui::{self, vec2, RichText, Stroke, Ui};

use crate::app::{Act, NewDbDialog};
use crate::domain::{DbChoices, DbKind};
use crate::sql::dialect_for;
use crate::ui::theme::pal;
use crate::ui::widgets::{buttons, page_strip, sql_preview, win, Choice};
use crate::worker::Req;

const WIDTH: f32 = 820.0;
/// Height of the page area under the tabs.
const BODY_HEIGHT: f32 = 460.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    PgGeneral,
    MySqlGeneral,
    MssqlGeneral,
    Extensions,
    Filegroups,
    Files,
    Advanced,
    Comment,
    SqlPreview,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Page::PgGeneral | Page::MySqlGeneral | Page::MssqlGeneral => "General",
            Page::Extensions => "Extensions",
            Page::Filegroups => "Filegroups",
            Page::Files => "Files",
            Page::Advanced => "Advanced",
            Page::Comment => "Comment",
            Page::SqlPreview => "SQL Preview",
        }
    }
}

/// The pages a server kind shows. The one place this window tells the kinds apart;
/// the SQL comes from the kind's dialect.
fn pages(kind: DbKind) -> &'static [Page] {
    match kind {
        DbKind::PostgreSql => &[Page::PgGeneral, Page::Extensions, Page::Comment, Page::SqlPreview],
        DbKind::MySql | DbKind::MariaDb => &[Page::MySqlGeneral, Page::SqlPreview],
        DbKind::SqlServer => &[Page::MssqlGeneral, Page::Filegroups, Page::Files, Page::Advanced, Page::Comment, Page::SqlPreview],
    }
}

pub(in crate::ui::dialogs) fn show(ctx: &egui::Context, d: &mut NewDbDialog, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    let pages = pages(d.kind);
    win("New Database").show(ctx, |ui| {
        ui.set_width(WIDTH);
        let labels: Vec<&str> = pages.iter().map(|p| p.label()).collect();
        page_strip(ui, &mut d.page, &labels);
        let page = pages.get(d.page).copied().unwrap_or(pages[0]);
        egui::Frame::new().stroke(Stroke::new(1.0, pal().border)).inner_margin(8).show(ui, |ui| {
            ui.set_min_size(vec2(ui.available_width(), BODY_HEIGHT));
            ui.set_max_height(BODY_HEIGHT);
            body(ui, page, d);
        });
        choice = buttons(ui, "OK", !d.db.name.trim().is_empty());
    });
    if choice == Choice::Ok {
        let script = dialect_for(d.kind).create_database(&d.db);
        acts.push(Act::Send(d.cid, Req::CreateDatabase { name: d.db.name.trim().to_string(), script }));
    }
    choice
}

fn body(ui: &mut Ui, page: Page, d: &mut NewDbDialog) {
    if page != Page::SqlPreview && page != Page::Comment {
        loading_note(ui, d);
    }
    let empty = DbChoices::default();
    let lists = match &d.choices {
        Some(Ok(c)) => c,
        _ => &empty,
    };
    let db = &mut d.db;
    match page {
        Page::PgGeneral => general::pg(ui, db, lists),
        Page::MySqlGeneral => general::mysql(ui, db, lists),
        Page::MssqlGeneral => general::mssql(ui, db, lists),
        Page::Extensions => extensions::show(ui, &mut db.pg, lists, &mut d.ext_pick),
        Page::Filegroups => mssql_pages::filegroups(ui, &mut db.mssql),
        Page::Files => mssql_pages::files(ui, &db.name, &mut db.mssql, lists),
        Page::Advanced => mssql_pages::advanced(ui, &mut db.mssql),
        Page::Comment => {
            ui.add_sized(ui.available_size(), egui::TextEdit::multiline(&mut db.comment).hint_text("Comment"));
        }
        Page::SqlPreview => preview(ui, d),
    }
}

/// A spinner while the server's lists load, or why they couldn't be read.
fn loading_note(ui: &mut Ui, d: &NewDbDialog) {
    match &d.choices {
        Some(Ok(_)) => {}
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Reading what the server offers…").color(pal().muted));
            });
        }
        Some(Err(e)) => {
            ui.add(egui::Label::new(RichText::new(format!("Couldn't read the server's lists: {}", e)).color(pal().err)).wrap());
        }
    }
}

fn preview(ui: &mut Ui, d: &NewDbDialog) {
    let name = d.db.name.trim();
    let statements = if name.is_empty() { vec![] } else { dialect_for(d.kind).create_database(&d.db).preview(name) };
    sql_preview(ui, &statements, "-- Type a database name on the General page");
}
