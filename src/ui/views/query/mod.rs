//! The SQL query editor tab.

mod complete_view;
mod editor;
mod results;
mod state;
mod summary_view;
mod toolbar;
#[cfg(test)]
mod summary_tests;

pub use state::QueryTab;
use state::{CompletePopup, SUMMARY_VIEW};

use eframe::egui::{self, Ui};

use crate::app::{Act, ConnState};
use crate::sql::{dialect_for, Catalog};
use crate::worker::Req;

pub fn query_view(ui: &mut Ui, t: &mut QueryTab, conns: &[ConnState], acts: &mut Vec<Act>) {
    let run_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::R) || i.consume_key(egui::Modifiers::NONE, egui::Key::F9));
    let save_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
    if save_key {
        acts.push(Act::SaveQuery(t.id));
    }
    let wanted = toolbar::show(ui, t, conns, acts);
    let explain = wanted.explain;
    if (run_key || wanted.run || explain) && !t.running {
        start_run(t, explain, acts);
    }
    let conn = conns.iter().find(|c| c.cfg.id == t.cid);
    let db = conn.and_then(|c| c.db(&t.db));
    let cat = Catalog {
        tables: db.map(|d| d.tables.as_slice()).unwrap_or_default(),
        routines: db.map(|d| d.routines.as_slice()).unwrap_or_default(),
        columns: db.map(|d| &d.columns),
        templates: conn.map(|c| dialect_for(c.cfg.kind).templates()),
    };
    editor_with_results(ui, t, &cat, acts);
}

/// The SQL editor with the result panel under it; also the materialized view
/// designer's Definition page.
/// `cat` feeds the editor's suggestions; an empty one still offers keywords and snippets.
pub fn editor_with_results(ui: &mut Ui, t: &mut QueryTab, cat: &Catalog, acts: &mut Vec<Act>) {
    results::panel(ui, t, acts);
    editor::panel(ui, t, cat, acts);
}

/// The SQL editor alone, filling the space (the Server Monitor's SQL tab).
pub fn editor_only(ui: &mut Ui, t: &mut QueryTab, cat: &Catalog, acts: &mut Vec<Act>) {
    editor::panel(ui, t, cat, acts);
}

/// The results alone: Message, Summary and the result tabs (the Server Monitor's Result tab).
pub fn results_only(ui: &mut Ui, t: &mut QueryTab, acts: &mut Vec<Act>) {
    results::contents(ui, t, acts);
}

/// Runs the editor's SQL (or its selection), as EXPLAIN when asked; results land in
/// `t` when the worker answers.
pub fn start_run(t: &mut QueryTab, explain: bool, acts: &mut Vec<Act>) {
    let Some(sql) = t.sql_to_run() else {
        acts.push(Act::Status("Nothing to run".into()));
        return;
    };
    t.running = true;
    t.error = None;
    acts.push(Act::Send(t.cid, Req::Query { tab: t.id, db: t.db.clone(), schema: t.schema.clone(), sql, explain }));
}
