//! The panel under the list, in two tabs: SQL, the selected row's statement in the SQL
//! editor; Result, its run's messages and result sets. It runs like a query tab
//! (Ctrl+R / F9) on the connection, and a run shows its Result tab.

use eframe::egui::{self, RichText, Ui};

use super::state::MonitorTab;
use crate::app::Act;
use crate::sql::{beautify, Catalog};
use crate::ui::icons::Icon;
use crate::ui::theme::pal;
use crate::ui::views::query::{editor_only, results_only, start_run};
use crate::ui::widgets::{tool_btn, tool_sep, toolbar_frame};

pub(super) fn panel(ui: &mut Ui, t: &mut MonitorTab, acts: &mut Vec<Act>) {
    egui::Panel::bottom(("monitor_detail", t.id)).resizable(true).default_size(320.0).min_size(140.0).show(ui, |ui| {
        let run_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::R) || i.consume_key(egui::Modifiers::NONE, egui::Key::F9));
        toolbar(ui, t, run_key, acts);
        if t.detail_page == 0 {
            editor_only(ui, &mut t.query, &Catalog::default(), acts);
        } else {
            results_only(ui, &mut t.query, acts);
        }
    });
}

/// The SQL and Result tabs, then Run, Explain, Beautify SQL and the database it runs in.
fn toolbar(ui: &mut Ui, t: &mut MonitorTab, run_key: bool, acts: &mut Vec<Act>) {
    toolbar_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.selectable_value(&mut t.detail_page, 0, "SQL");
            ui.selectable_value(&mut t.detail_page, 1, "Result");
            tool_sep(ui);
            let idle = !t.query.running;
            let run = tool_btn(ui, Some(Icon::Run), "Run", idle).on_hover_text("Run the statement (Ctrl+R)").clicked() || run_key;
            let explain = tool_btn(ui, None, "Explain", idle).clicked();
            if (run || explain) && idle {
                start_run(&mut t.query, explain, acts);
                t.detail_page = 1;
            }
            if tool_btn(ui, None, "Beautify SQL", true).clicked() {
                (t.query.sql, t.detail_page) = (beautify(&t.query.sql), 0);
            }
            if t.query.running {
                ui.spinner();
            }
            let db = if t.query.db.is_empty() { "the default database".to_string() } else { t.query.db.clone() };
            ui.label(RichText::new(format!("  runs in {}", db)).color(pal().muted));
        });
    });
}
