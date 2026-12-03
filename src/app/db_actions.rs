//! Databases, folders, the object mode and the DDL cache.

use super::{Confirm, Dbz, Dialog, FolderRef, NewDbDialog, ObjMode, ObjRef, Sel};
use crate::db::DbError;
use crate::domain::DbChoices;
use crate::worker::Req;

impl Dbz {
    /// Asks for the columns of the tables not loaded or asked for yet.
    pub(super) fn want_columns(&mut self, cid: u64, db: String, tables: Vec<String>) {
        let Some(d) = self.ws.db_mut(cid, &db) else { return };
        let new: Vec<String> = tables.into_iter().filter(|t| !d.columns.contains_key(t) && d.columns_pending.insert(t.clone())).collect();
        for table in new {
            self.send(cid, Req::Columns { db: db.clone(), table });
        }
    }

    pub(super) fn toggle_db(&mut self, cid: u64, db: String) {
        match self.ws.db_mut(cid, &db) {
            Some(d) if d.expanded => d.expanded = false,
            _ => self.open_db(cid, db),
        }
    }

    pub(super) fn open_db(&mut self, cid: u64, db: String) {
        let load = self.ws.db_mut(cid, &db).is_some_and(|d| {
            d.expanded = true;
            let load = !d.loaded && !d.loading;
            d.loading |= load;
            load
        });
        if load {
            self.load_db(cid, &db);
        }
        if let Some(c) = self.ws.conn_mut(cid) {
            c.expanded = true;
        }
        self.ws.sel = Sel::db(cid, db);
        if self.ws.mode == ObjMode::Users {
            self.ws.mode = ObjMode::Tables;
        }
    }

    /// Asks for schemas, tables and routines and re-reads saved files. Schemas go first
    /// so the tree already knows them when the tables arrive and mark the database loaded.
    fn load_db(&mut self, cid: u64, db: &str) {
        self.send(cid, Req::Schemas(db.to_string()));
        self.send(cid, Req::Tables(db.to_string()));
        self.send(cid, Req::Routines(db.to_string()));
        self.scan_files(cid, db);
    }

    pub(super) fn close_db(&mut self, cid: u64, db: &str) {
        if let Some(d) = self.ws.db_mut(cid, db) {
            d.expanded = false;
            d.loaded = false;
            d.schemas.clear();
            d.tables.clear();
            d.routines.clear();
        }
    }

    pub(super) fn refresh_db(&mut self, cid: u64, db: String) {
        if let Some(d) = self.ws.db_mut(cid, &db) {
            d.loading = true;
        }
        self.load_db(cid, &db);
        self.ws.ddl_cache.retain(|k, _| !(k.0 == cid && k.1 == db));
    }

    /// Opens New Database and asks the server what it offers for the drop-downs.
    pub(super) fn new_db(&mut self, cid: u64) {
        let kind = self.ws.kind_of(cid);
        self.dialogs.dialog = Some(Dialog::NewDb(Box::new(NewDbDialog::new(cid, kind))));
        self.send(cid, Req::DbChoices);
    }

    /// The New Database lists came back; a window closed or for another connection drops them.
    pub(super) fn db_choices(&mut self, cid: u64, r: Result<DbChoices, DbError>) {
        let Some(Dialog::NewDb(d)) = self.dialogs.dialog.as_mut() else { return };
        if d.cid == cid {
            d.choices = Some(r.map_err(|e| e.to_string()));
        }
    }

    pub(super) fn drop_db(&mut self, cid: u64, db: String) {
        let msg = format!("Are you sure you want to delete the database \"{}\"? All of its tables and data will be lost.", db);
        self.confirm("Delete Database", msg, Confirm::DropDb(cid, db));
    }

    pub(super) fn select_folder(&mut self, f: FolderRef) {
        self.ws.mode = f.mode;
        self.ws.active = 0;
        self.ws.sel = Sel::in_schema(f.cid, f.db, f.schema, None);
    }

    pub(super) fn toggle_folder(&mut self, f: FolderRef) {
        let Some(d) = self.ws.db_mut(f.cid, &f.db) else { return };
        let key = (f.schema, f.mode);
        if !d.open_folders.remove(&key) {
            d.open_folders.insert(key);
        }
    }

    pub(super) fn toggle_schema(&mut self, cid: u64, db: &str, schema: String) {
        let Some(d) = self.ws.db_mut(cid, db) else { return };
        if !d.open_schemas.remove(&schema) {
            d.open_schemas.insert(schema);
        }
    }

    pub(super) fn set_mode(&mut self, m: ObjMode) {
        if self.ws.mode != m {
            self.ws.sel.obj = None;
        }
        self.ws.mode = m;
        self.ws.active = 0;
        if let (ObjMode::Users, Some(cid)) = (m, self.ws.sel.cid) {
            self.load_users(cid);
        }
        if let (ObjMode::Queries | ObjMode::Backups, Some((cid, db))) = (m, self.ws.sel.conn_db()) {
            self.scan_files(cid, &db);
        }
    }

    /// Fetches DDL for the info pane, with an empty placeholder while it loads.
    pub(super) fn load_ddl(&mut self, obj: ObjRef, is_view: bool) {
        self.ws.ddl_cache.insert((obj.cid, obj.db.clone(), obj.name.clone()), Ok(String::new()));
        self.send(obj.cid, Req::Ddl { db: obj.db, table: obj.name, is_view });
    }
}
