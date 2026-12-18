//! Open dialogs and what the user has typed into them.

use std::time::Instant;

use super::actions::Confirm;
use super::recovery::RecoveryEntry;
use crate::domain::{AiConfig, ConnConfig, DbChoices, DbKind, NewDatabase};
use crate::transfer::{ConnSource, ExportOptions, ImportOptions};

pub enum Dialog {
    Confirm { title: String, msg: String, action: Confirm },
    NewDb(Box<NewDbDialog>),
    Export { cid: u64, db: String, opts: ExportOptions },
    Import { cid: u64, db: String, opts: ImportOptions },
    RunFile { cid: u64, db: String, path: String, cont: bool },
    /// The path, on the server's computer, of a SQL Server backup to restore into `db`.
    ServerRestore { cid: u64, db: String, path: String },
    SaveQuery { tab: u64, name: String },
    /// The name of a new materialized view, asked on its first save.
    NameMatView { tab: u64, name: String },
    Rename { cid: u64, db: String, table: String, new: String },
    /// Import Connections: the tool and its file (blank: the tool's default place).
    ImportConns { source: ConnSource, path: String },
    /// Backup Connections: the file, and the passphrase typed twice.
    BackupConns { path: String, pass: String, again: String },
    /// Restore Connections: the backup file and its passphrase.
    RestoreConns { path: String, pass: String },
    About,
    /// AI Settings, with the outcome of its Test button.
    AiSettings { cfg: AiConfig, test: Option<Result<String, String>>, testing: bool },
    /// Unsaved queries the last run left, each with its tick.
    Recovery(Vec<(bool, RecoveryEntry)>),
}

/// The New / Edit Connection window.
pub struct ConnDialog {
    /// The connection being edited; None for a new one.
    pub editing: Option<u64>,
    pub cfg: ConnConfig,
    pub page: usize,
    pub test: Option<Result<String, String>>,
    pub test_id: Option<u64>,
    /// A new connection's first step: picking the kind of server.
    pub choosing_kind: bool,
    /// The search box of that step.
    pub kind_filter: String,
}

impl ConnDialog {
    /// Edit Connection: straight to the form.
    pub fn new(editing: Option<u64>, cfg: ConnConfig) -> Self {
        ConnDialog { editing, cfg, page: 0, test: None, test_id: None, choosing_kind: false, kind_filter: String::new() }
    }

    /// New Connection: the kind first, then the form with `cfg`.
    pub fn pick_kind(cfg: ConnConfig) -> Self {
        ConnDialog { choosing_kind: true, ..ConnDialog::new(None, cfg) }
    }
}

/// The New Database window of connection `cid`.
pub struct NewDbDialog {
    pub cid: u64,
    pub kind: DbKind,
    pub db: NewDatabase,
    /// What the server offers; None while it loads, the error when it couldn't be read.
    pub choices: Option<Result<DbChoices, String>>,
    /// The open page, an index into the pages the server kind shows.
    pub page: usize,
    /// The extension highlighted on the Extensions page.
    pub ext_pick: Option<String>,
}

impl NewDbDialog {
    pub fn new(cid: u64, kind: DbKind) -> Self {
        NewDbDialog { cid, kind, db: NewDatabase::default(), choices: None, page: 0, ext_pick: None }
    }
}

/// A long file task a worker is running (dump, restore, import, …).
pub struct RunningTask {
    pub cid: u64,
    /// What it is doing, e.g. "Dumping shop to shop.sql…".
    pub label: String,
    pub started: Instant,
}

#[derive(Default)]
pub struct DialogState {
    pub alert: Option<(String, String)>,
    pub dialog: Option<Dialog>,
    pub conn: Option<ConnDialog>,
    /// Shown as a "please wait" window until the task's reply arrives.
    pub task: Option<RunningTask>,
    /// (title, message) of a change the AI proposed. Its own slot, so it neither
    /// replaces nor is replaced by a dialog the user opened.
    pub ai_confirm: Option<(String, String)>,
}

impl DialogState {
    pub fn any_open(&self) -> bool {
        self.alert.is_some() || self.dialog.is_some() || self.conn.is_some() || self.task.is_some() || self.ai_confirm.is_some()
    }
}
