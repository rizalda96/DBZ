//! Data tab toolbar, with the visual filter under it when shown.

use eframe::egui::Ui;

use super::{filter_view, find_bar, reload, DataTab};
use crate::app::{Act, ObjRef};
use crate::ui::icons::Icon;
use crate::ui::widgets::{tool_btn, tool_sep, toolbar_frame};

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, editable: bool, acts: &mut Vec<Act>) {
    toolbar_frame().show(ui, |ui| {
        ui.horizontal(|ui| buttons(ui, t, editable, acts));
        if t.find.open {
            find_bar::show(ui, t);
        }
        if t.show_filter {
            filter_view::show(ui, t, acts);
        }
    });
}

fn buttons(ui: &mut Ui, t: &mut DataTab, editable: bool, acts: &mut Vec<Act>) {
    ui.spacing_mut().item_spacing.x = 2.0;
    if tool_btn(ui, Some(Icon::Filter), if t.show_filter { "Hide Filter" } else { "Filter" }, true).clicked() {
        t.show_filter = !t.show_filter;
    }
    if tool_btn(ui, None, "Clear Sort", t.order.is_some()).clicked() {
        t.order = None;
        reload(t, acts);
    }
    tool_sep(ui);
    if tool_btn(ui, Some(Icon::Import), "Import", editable).clicked() {
        acts.push(Act::Import(t.cid, t.db.clone(), Some(t.table.clone())));
    }
    let tip = if t.export_source().is_some() { "Export the rows the applied filter and sort show" } else { "Export every row of this table" };
    if tool_btn(ui, Some(Icon::Export), "Export", true).on_hover_text(tip).clicked() {
        acts.push(Act::Export(ObjRef::new(t.cid, &t.db, &t.table)));
    }
    tool_sep(ui);
    if tool_btn(ui, Some(Icon::Design), "Design Table", editable).clicked() {
        acts.push(Act::DesignTable(t.cid, t.db.clone(), Some(t.table.clone())));
    }
    if t.loading || t.saving {
        ui.add_space(8.0);
        ui.spinner();
    }
}

