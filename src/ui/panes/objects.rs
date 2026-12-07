//! The Objects tab: databases of a connection, or the objects of a database.

use eframe::egui::{self, RichText, Ui};

use super::object_menus::{db_menu, multi_menu, object_menu, open_act, DbTarget};
use super::objects_toolbar;
use crate::app::{Act, ConnState, DbState, ObjMode, ObjRef, Pick, Workspace};
use crate::domain::DbKind;
use crate::shared::fmt_bytes;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::pal;
use crate::ui::widgets::{result_grid, GridSel, ObjRow, ObjectTable, RowEv, Sorting, TableEv};

const TABLE_HEADERS: [&str; 6] = ["Name", "Rows", "Data Length", "Engine", "Modified Date", "Comment"];
/// For servers that keep no table dates (PostgreSQL).
const UNDATED_TABLE_HEADERS: [&str; 5] = ["Name", "Rows", "Data Length", "Engine", "Comment"];
/// Where Modified Date sits in [`TABLE_HEADERS`].
const DATE_COLUMN: usize = 4;
const VIEW_HEADERS: [&str; 3] = ["Name", "Owner / Engine", "Comment"];

pub fn objects(ui: &mut Ui, ws: &Workspace, filter_text: &mut String, acts: &mut Vec<Act>) {
    objects_toolbar::show(ui, ws, filter_text, acts);
    breadcrumb(ui, ws);
    let filter = filter_text.to_lowercase();
    let Some(cid) = ws.sel.cid else {
        welcome(ui, acts);
        return;
    };
    let Some(c) = ws.conn(cid) else { return };
    if ws.mode == ObjMode::Users {
        users(ui, c, acts);
        return;
    }
    let Some(dbn) = ws.sel.db.clone() else {
        databases(ui, c, &filter, acts);
        return;
    };
    let Some(d) = c.db(&dbn) else { return };
    if !d.loaded {
        not_loaded(ui, cid, d, acts);
        return;
    }
    let list = ObjectList { ws, cid, d, filter: &filter };
    if let Some((name, is_view)) = list.show(ui, acts) {
        acts.push(open_act(ws.mode, ObjRef::new(cid, &dbn, &name), is_view));
    }
}

fn breadcrumb(ui: &mut Ui, ws: &Workspace) {
    let Some(c) = ws.sel.cid.and_then(|c| ws.conn(c)) else { return };
    let crumb = match &ws.sel.db {
        Some(d) if ws.mode != ObjMode::Users => {
            let schema = ws.sel.schema.as_ref().map(|s| format!("   ›   {}", s)).unwrap_or_default();
            format!("{}   ›   {}{}   ›   {}", c.cfg.name, d, schema, ws.mode.label())
        }
        _ => format!("{}   ›   {}", c.cfg.name, if ws.mode == ObjMode::Users { "Users" } else { "Databases" }),
    };
    egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.label(RichText::new(crumb).color(pal().muted).size(12.0));
    });
}

fn welcome(ui: &mut Ui, acts: &mut Vec<Act>) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        icons::logo(ui, 96.0);
        ui.add_space(10.0);
        ui.label(RichText::new("Welcome to DBZ").size(20.0).strong());
        ui.label(RichText::new("Select a connection on the left, or create a new one.").color(pal().muted));
        ui.add_space(12.0);
        for k in DbKind::ALL {
            if ui.button(format!("New {} Connection…", k.label())).clicked() {
                acts.push(Act::NewConn(k));
            }
        }
    });
}

fn users(ui: &mut Ui, c: &ConnState, acts: &mut Vec<Act>) {
    match &c.users {
        None => {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                if c.is_open() {
                    ui.spinner();
                    ui.label("Loading users…");
                } else if ui.button("Open Connection").clicked() {
                    acts.push(Act::OpenConn(c.cfg.id));
                }
            });
        }
        Some(Err(e)) => {
            ui.colored_label(pal().err, format!("  {}", e));
        }
        Some(Ok(rs)) => {
            // The Users list stays in the server's order; what is selected in it lives
            // between frames in egui's memory.
            let sel_id = ui.scope_id().with(("users_sel", c.cfg.id));
            let mut sel: GridSel = ui.data(|d| d.get_temp(sel_id)).unwrap_or_default();
            result_grid(ui, ("users", c.cfg.id), rs, &mut sel, Sorting::None);
            ui.data_mut(|d| d.insert_temp(sel_id, sel));
        }
    }
}

fn databases(ui: &mut Ui, c: &ConnState, filter: &str, acts: &mut Vec<Act>) {
    let cid = c.cfg.id;
    if !c.is_open() {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(format!("\"{}\" is not open.", c.cfg.name)).color(pal().muted));
            if ui.button("Open Connection").clicked() {
                acts.push(Act::OpenConn(cid));
            }
        });
        return;
    }
    let rows: Vec<&DbState> = c.dbs.iter().filter(|d| filter.is_empty() || d.name.to_lowercase().contains(filter)).collect();
    let mut open = None;
    let row = |i: usize| {
        let d = rows[i];
        let tables = if d.loaded { d.tables.len().to_string() } else { String::new() };
        let status = if d.expanded { "Open".into() } else { String::new() };
        ObjRow { cells: vec![d.name.clone(), tables, status], icon: Icon::Database { open: false }, selected: false }
    };
    ObjectTable { headers: &["Name", "Tables", "Status"], rows: rows.len() }.show(ui, "dblist", row, |i, e| match e {
        RowEv::Double => open = Some(i),
        RowEv::Click(_) | RowEv::RightClick | RowEv::DragStart | RowEv::DragTo => {}
        RowEv::Menu(ui) => db_menu(ui, DbTarget { cid, db: &rows[i].name, expanded: rows[i].expanded, archives: c.cfg.kind.archive_tools().is_some() }, acts),
    });
    if let Some(i) = open {
        acts.push(Act::OpenDb(cid, rows[i].name.clone()));
    }
}

fn not_loaded(ui: &mut Ui, cid: u64, d: &DbState, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        if d.loading {
            ui.spinner();
            ui.label("Loading objects…");
        } else if let Some(e) = &d.error {
            ui.colored_label(pal().err, e);
        } else if ui.button("Open Database").clicked() {
            acts.push(Act::OpenDb(cid, d.name.clone()));
        }
    });
}

/// Ctrl+A while no text box has the keyboard (Ctrl+Shift+A opens the AI panel).
fn select_all_pressed(ui: &Ui) -> bool {
    let typing = ui.memory(|m| m.focused().is_some());
    !typing && ui.input_mut(|i| !i.modifiers.shift && i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
}

fn empty_note(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(format!("   {}", text)).color(pal().muted));
}

/// The objects of one database in the current mode.
struct ObjectList<'a> {
    ws: &'a Workspace,
    cid: u64,
    d: &'a DbState,
    filter: &'a str,
}

/// One listed object: name, is-view, cells.
type Listed = (String, bool, Vec<String>);
/// Headers, listed objects, and the note shown when there are none.
type Contents = (&'static [&'static str], Vec<Listed>, &'static str);

impl ObjectList<'_> {
    /// Draws the list and pushes selection changes; returns (name, is_view) of a double-clicked row.
    fn show(&self, ui: &mut Ui, acts: &mut Vec<Act>) -> Option<(String, bool)> {
        let mode = self.ws.mode;
        let (headers, items, empty) = self.contents(mode)?;
        if items.is_empty() && self.filter.is_empty() {
            empty_note(ui, empty);
        }
        let sel = &self.ws.sel;
        let names: Vec<String> = items.iter().map(|it| it.0.clone()).collect();
        acts.extend(sel.keep_listed(&names).map(Act::Select));
        if select_all_pressed(ui) {
            acts.push(Act::Select(sel.pick_all(&names)));
        }
        let icon = if mode == ObjMode::Tables { Icon::Table } else if mode == ObjMode::Views { Icon::View } else { mode.icon() };
        let row = |i: usize| ObjRow { cells: items[i].2.clone(), icon, selected: sel.holds(&names[i]) };
        let mut open = None;
        let blank = ObjectTable { headers, rows: items.len() }.show(ui, ("olist", mode as u8), row, |i, ev| match ev {
            RowEv::Click(m) => acts.push(Act::Select(sel.click(&names, i, Pick::from_keys(m.shift, m.command)))),
            // Right-clicking outside the picked rows selects that row alone, as in a file manager.
            RowEv::RightClick if !sel.holds(&names[i]) => acts.push(Act::Select(sel.click(&names, i, Pick::Only))),
            RowEv::RightClick => {}
            RowEv::DragStart => acts.push(Act::Select(sel.click(&names, i, Pick::Only))),
            RowEv::DragTo => acts.push(Act::Select(sel.click(&names, i, Pick::Range))),
            RowEv::Double => open = Some((names[i].clone(), items[i].1)),
            RowEv::Menu(ui) if sel.picked.len() > 1 && sel.holds(&names[i]) => multi_menu(ui, mode, &ObjRef::new(self.cid, &self.d.name, ""), &sel.picked, acts),
            RowEv::Menu(ui) => object_menu(ui, mode, &ObjRef::new(self.cid, &self.d.name, &names[i]), acts),
        });
        match blank {
            Some(TableEv::BlankClick) => acts.push(Act::Select(sel.unpick())),
            Some(TableEv::Band(first, last)) => acts.push(Act::Select(sel.pick_span(&names, first, last))),
            None => {}
        }
        open
    }

    /// What the list shows in `mode`; None for Users, which has its own grid.
    fn contents(&self, mode: ObjMode) -> Option<Contents> {
        let contents: Contents = match mode {
            ObjMode::Tables => self.table_contents(),
            ObjMode::Views => (&VIEW_HEADERS, self.tables(mode), "No views in this database."),
            ObjMode::MatViews => (&VIEW_HEADERS, self.tables(mode), "No materialized views in this schema."),
            ObjMode::Functions => (&["Name", "Type", "Returns"], self.routines(), "No functions or procedures in this database."),
            ObjMode::Queries => (&["Name", "Size", "Modified Date"], self.files(mode), "No saved queries yet. Open a New Query and press Save."),
            ObjMode::Backups => (&["Name", "Size", "Modified Date"], self.files(mode), "No backups yet. Press New Backup to make one."),
            ObjMode::Users => return None,
        };
        Some(contents)
    }

    /// Tables, with Modified Date only when the server reports table dates at all
    /// (decided over every table, so the column does not come and go while filtering).
    fn table_contents(&self) -> Contents {
        let empty = "No tables yet. Press New Table to create one.";
        let mut items = self.tables(ObjMode::Tables);
        if self.d.tables.iter().any(|t| !t.modified.is_empty() || !t.created.is_empty()) {
            return (&TABLE_HEADERS, items, empty);
        }
        for item in &mut items {
            item.2.remove(DATE_COLUMN);
        }
        (&UNDATED_TABLE_HEADERS, items, empty)
    }

    fn matches(&self, name: &str) -> bool {
        self.filter.is_empty() || name.to_lowercase().contains(self.filter)
    }

    /// True unless another schema than `schema` is selected.
    fn in_schema(&self, schema: &str) -> bool {
        self.ws.sel.schema.as_deref().is_none_or(|s| s == schema)
    }

    fn tables(&self, mode: ObjMode) -> Vec<Listed> {
        let tables = self.d.tables.iter().filter(|t| mode.holds(t) && self.in_schema(&t.schema) && self.matches(&t.name));
        if mode != ObjMode::Tables {
            return tables.map(|t| (t.name.clone(), true, vec![t.name.clone(), t.engine.clone(), t.comment.clone()])).collect();
        }
        tables
            .map(|t| {
                let modified = if t.modified.is_empty() { t.created.clone() } else { t.modified.clone() };
                let cells = vec![t.name.clone(), t.rows.map(|r| r.to_string()).unwrap_or_default(), t.data_length.map(fmt_bytes).unwrap_or_default(), t.engine.clone(), modified, t.comment.clone()];
                (t.name.clone(), false, cells)
            })
            .collect()
    }

    fn routines(&self) -> Vec<Listed> {
        self.d.routines.iter().filter(|r| self.in_schema(&r.schema) && self.matches(&r.name)).map(|r| (r.name.clone(), false, vec![r.name.clone(), r.kind.clone(), r.returns.clone()])).collect()
    }

    fn files(&self, mode: ObjMode) -> Vec<Listed> {
        self.d.files(mode).iter().filter(|f| self.matches(&f.name)).map(|f| (f.name.clone(), false, vec![f.name.clone(), fmt_bytes(f.size), f.modified.clone()])).collect()
    }
}
