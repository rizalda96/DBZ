//! The visual filter: rows of `[x] field op value [+] [()+]`, joined by and/or (click
//! to switch), groups in parentheses, Apply / Clear and the WHERE it makes.

use eframe::egui::{self, RichText, Ui};

use super::{reload, DataTab};
use crate::app::Act;
use crate::domain::{Arity, Condition, Filter, FilterEntry, FilterNode, FilterOp};
use crate::ui::theme::pal;
use crate::ui::widgets::search_list;

/// Each group level moves its rows this far right.
const INDENT: f32 = 20.0;
const MAX_HEIGHT: f32 = 220.0;
/// Longest value text shown in a row.
const VALUE_CHARS: usize = 40;

/// A change asked for while drawing; applied after, when nothing borrows the filter.
enum Cmd {
    Toggle(Vec<usize>),
    Joiner(Vec<usize>),
    Column(Vec<usize>, String),
    Op(Vec<usize>, FilterOp),
    Value(Vec<usize>),
    AddAfter(Vec<usize>),
    GroupAfter(Vec<usize>),
    AddInto(Vec<usize>),
    Remove(Vec<usize>),
}

/// What the rows need besides their entry.
struct Cx<'a> {
    columns: &'a [String],
    cmd: &'a mut Option<Cmd>,
}

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    let mut cmd = None;
    egui::ScrollArea::vertical().max_height(MAX_HEIGHT).auto_shrink([false, true]).id_salt(("dfilter", t.id)).show(ui, |ui| {
        let mut cx = Cx { columns: &t.columns, cmd: &mut cmd };
        entries(ui, &t.filter.entries, &[], &mut cx);
        if t.filter.entries.is_empty() && ui.button("+ Add condition").clicked() {
            *cx.cmd = Some(Cmd::AddAfter(Vec::new()));
        }
    });
    footer(ui, t, acts);
    if let Some(c) = cmd {
        run(t, c, acts);
    }
}

fn entries(ui: &mut Ui, list: &[FilterEntry], parent: &[usize], cx: &mut Cx) {
    for (i, e) in list.iter().enumerate() {
        let mut path = parent.to_vec();
        path.push(i);
        match &e.node {
            FilterNode::Cond(c) => condition_row(ui, e, c, &path, cx),
            FilterNode::Group(items) => group(ui, e, items, &path, cx),
        }
    }
}

fn condition_row(ui: &mut Ui, e: &FilterEntry, c: &Condition, path: &[usize], cx: &mut Cx) {
    ui.horizontal(|ui| {
        lead(ui, e, path, cx);
        if c.op != FilterOp::Custom {
            column_menu(ui, &c.column, path, cx);
        }
        op_menu(ui, c.op, path, cx);
        if c.op.arity() != Arity::None && link(ui, &value_text(c)).on_hover_text("Click to set the value").clicked() {
            *cx.cmd = Some(Cmd::Value(path.to_vec()));
        }
        add_buttons(ui, path, cx);
        remove_button(ui, path, cx);
    });
}

/// `(`, the group's rows, then `)` with the buttons that add after the group.
fn group(ui: &mut Ui, e: &FilterEntry, items: &[FilterEntry], path: &[usize], cx: &mut Cx) {
    ui.horizontal(|ui| {
        lead(ui, e, path, cx);
        ui.label(RichText::new("(").strong());
        if ui.small_button("+").on_hover_text("Add a condition inside these parentheses").clicked() {
            *cx.cmd = Some(Cmd::AddInto(path.to_vec()));
        }
        remove_button(ui, path, cx);
    });
    entries(ui, items, path, cx);
    ui.horizontal(|ui| {
        // Lined up with the "(" past the tick box.
        ui.add_space(indent(path) + ui.spacing().icon_width + ui.spacing().item_spacing.x);
        ui.label(RichText::new(")").strong());
        add_buttons(ui, path, cx);
    });
}

fn indent(path: &[usize]) -> f32 {
    INDENT * path.len().saturating_sub(1) as f32
}

/// Indent, the tick box, and "and"/"or" for all but a list's first entry.
fn lead(ui: &mut Ui, e: &FilterEntry, path: &[usize], cx: &mut Cx) {
    ui.add_space(indent(path));
    let mut on = e.enabled;
    if ui.checkbox(&mut on, "").on_hover_text("Untick to leave this out without deleting it").changed() {
        *cx.cmd = Some(Cmd::Toggle(path.to_vec()));
    }
    if path.last().is_some_and(|i| *i > 0) && link(ui, e.joiner.label()).on_hover_text("Click to switch between and / or").clicked() {
        *cx.cmd = Some(Cmd::Joiner(path.to_vec()));
    }
}

fn column_menu(ui: &mut Ui, column: &str, path: &[usize], cx: &mut Cx) {
    let shown = if column.is_empty() { "<field>" } else { column };
    ui.menu_button(RichText::new(shown).color(pal().accent), |ui| {
        let id = ui.make_persistent_id(("dfilter_col", path));
        if let Some(picked) = search_list(ui, id, column, cx.columns.iter().map(String::as_str)) {
            *cx.cmd = Some(Cmd::Column(path.to_vec(), picked));
        }
    });
}

fn op_menu(ui: &mut Ui, op: FilterOp, path: &[usize], cx: &mut Cx) {
    ui.menu_button(RichText::new(op.label()).color(pal().accent), |ui| {
        for o in FilterOp::ALL {
            if ui.selectable_label(o == op, o.label()).clicked() {
                *cx.cmd = Some(Cmd::Op(path.to_vec(), o));
                ui.close();
            }
        }
    });
}

fn add_buttons(ui: &mut Ui, path: &[usize], cx: &mut Cx) {
    if ui.small_button("+").on_hover_text("Add a condition after this (joined with and)").clicked() {
        *cx.cmd = Some(Cmd::AddAfter(path.to_vec()));
    }
    if ui.small_button("()+").on_hover_text("Add a group in parentheses after this").clicked() {
        *cx.cmd = Some(Cmd::GroupAfter(path.to_vec()));
    }
}

fn remove_button(ui: &mut Ui, path: &[usize], cx: &mut Cx) {
    if ui.small_button("×").on_hover_text("Remove").clicked() {
        *cx.cmd = Some(Cmd::Remove(path.to_vec()));
    }
}

/// Text that looks like a link: field, operator, value, and/or.
fn link(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(pal().accent)).frame(false))
}

/// `<?>` until a value is set, then the value, the range or the list, shortened.
fn value_text(c: &Condition) -> String {
    let quoted = |v: &String| if v.is_empty() { "''".to_string() } else { v.clone() };
    let text = match (c.values.as_slice(), c.op.arity()) {
        ([], _) => return "<?>".into(),
        ([from, to], Arity::Two) => format!("{} and {}", quoted(from), quoted(to)),
        (all, Arity::List) => all.iter().map(quoted).collect::<Vec<_>>().join(", "),
        ([first, ..], _) => quoted(first),
    };
    if text.chars().count() <= VALUE_CHARS {
        return text;
    }
    format!("{}…", text.chars().take(VALUE_CHARS).collect::<String>())
}

/// Apply / Clear and the WHERE the filter makes.
fn footer(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if ui.button("Apply").clicked() {
            t.apply_filter();
            reload(t, acts);
        }
        if ui.button("Clear").clicked() {
            t.filter = Filter::default();
            t.apply_filter();
            reload(t, acts);
        }
        let preview = t.filter_preview();
        let text = if preview.is_empty() { "No conditions: every row is shown".to_string() } else { format!("WHERE {}", preview) };
        ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0).color(pal().muted)).truncate());
    });
}

fn run(t: &mut DataTab, cmd: Cmd, acts: &mut Vec<Act>) {
    match cmd {
        Cmd::Toggle(p) => {
            if let Some(e) = t.filter.entry_mut(&p) {
                e.enabled = !e.enabled;
            }
        }
        Cmd::Joiner(p) => {
            if let Some(e) = t.filter.entry_mut(&p) {
                e.joiner = e.joiner.toggled();
            }
        }
        Cmd::Column(p, column) => {
            if let Some(c) = t.filter.condition_mut(&p) {
                c.column = column;
            }
        }
        Cmd::Op(p, op) => {
            if let Some(c) = t.filter.condition_mut(&p) {
                c.set_op(op);
            }
        }
        Cmd::Value(p) => {
            if let Some(req) = t.open_value_edit(p) {
                acts.push(Act::Send(t.cid, req));
            }
        }
        Cmd::AddAfter(p) => {
            let node = t.new_condition();
            t.filter.insert_after(&p, node);
        }
        Cmd::GroupAfter(p) => {
            let node = FilterNode::Group(vec![FilterEntry::new(t.new_condition())]);
            t.filter.insert_after(&p, node);
        }
        Cmd::AddInto(p) => {
            let node = t.new_condition();
            t.filter.insert(&p, 0, node);
        }
        Cmd::Remove(p) => t.filter.remove(&p),
    }
}
