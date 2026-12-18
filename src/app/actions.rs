//! Messages from the UI to the app. Widgets push these; `Dbz::do_act` handles them.

use super::recovery::RecoveryEntry;
use super::state::{ObjMode, Sel};
use crate::domain::{AiConfig, ConnConfig, RelationKind, RoutineInfo};
use crate::transfer::{ArchivePart, ConnSource, ExportSource};
use crate::ui::theme::ThemePref;
use crate::worker::Req;

/// A table or view in a database of a connection.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjRef {
    pub cid: u64,
    pub db: String,
    pub name: String,
}

impl ObjRef {
    pub fn new(cid: u64, db: &str, name: &str) -> Self {
        ObjRef { cid, db: db.to_string(), name: name.to_string() }
    }
}

/// A folder in the connection tree (Tables, Views…), of a database or one of its schemas.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderRef {
    pub cid: u64,
    pub db: String,
    pub schema: Option<String>,
    pub mode: ObjMode,
}

pub enum Act {
    // connections
    Send(u64, Req),
    EnsureOpen(u64),
    OpenConn(u64),
    CloseConn(u64),
    ToggleConn(u64),
    EditConn(u64),
    /// The New Connection window, at its first step: the kind of server.
    NewConn,
    DupConn(u64),
    DeleteConn(u64),
    RefreshConn(u64),
    TestConn(ConnConfig),
    SaveConn { editing: Option<u64>, cfg: ConnConfig },
    CloseConnDialog,
    /// File › Import Connections: opens its dialog.
    ShowImportConns,
    /// Reads another tool's connections from a file (blank: its default place) and adds them.
    ImportConns(ConnSource, String),
    /// File › Backup Connections / Restore Connections: open their dialogs.
    ShowBackupConns,
    ShowRestoreConns,
    /// Writes every connection, with its saved password, to `path` sealed with `passphrase`.
    BackupConns { path: String, passphrase: String },
    /// Adds the connections of the backup at `path` that aren't in the list yet.
    RestoreConns { path: String, passphrase: String },
    LoadUsers(u64),
    /// The connection's Server Monitor tab: the queries running on the server.
    OpenMonitor(u64),
    /// Server Monitor tab `id`: Start (Live, or Record everything after a confirmation).
    RecordStart(u64),
    /// Server Monitor tab `id`: Stop recording and put the server back.
    RecordStop(u64),
    // databases
    ToggleDb(u64, String),
    OpenDb(u64, String),
    CloseDb(u64, String),
    RefreshDb(u64, String),
    /// Loads the column names of these tables for the SQL editor's suggestions.
    WantColumns(u64, String, Vec<String>),
    NewDb(u64),
    DropDb(u64, String),
    // selection and navigation
    Select(Sel),
    SelectFolder(FolderRef),
    ToggleFolder(FolderRef),
    ToggleSchema(u64, String, String),
    SetMode(ObjMode),
    LoadDdl(ObjRef, bool),
    // tables and routines
    OpenTable(ObjRef, bool),
    DesignTable(u64, String, Option<String>),
    /// Opens a view's query in a Design View tab.
    DesignView(ObjRef),
    /// Saves a Design View tab's query as its view's definition.
    RunView(u64),
    DropTables(u64, String, Vec<String>, RelationKind),
    Truncate(ObjRef),
    Rename(ObjRef),
    DropRoutine(ObjRef, String),
    /// Opens a function's or procedure's definition in a query tab.
    DesignRoutine(ObjRef),
    /// Opens a query tab with a statement that runs the function or procedure.
    ExecRoutine(ObjRef),
    /// A query tab with the server's "new function" template.
    NewRoutine(u64, String),
    // queries
    NewQuery(u64, String, String),
    /// A new query that starts with a SELECT of the table, in the server's syntax.
    QueryTable(ObjRef),
    OpenSavedQuery(ObjRef),
    DeleteQuery(ObjRef),
    SaveQuery(u64),
    WriteQuery(u64, String),
    /// Materialized view designer: open a new one in (connection, database).
    NewMatView(u64, String),
    /// Save the designer in this tab (asks for a name the first time).
    SaveMatView(u64),
    /// The name typed in its Save dialog.
    NameMatView(u64, String),
    OpenSqlFile,
    /// The Recovery dialog's answer: the queries to reopen (none on Cancel).
    Recover(Vec<RecoveryEntry>),
    // files
    Export(ObjRef),
    /// The Export wizard for some of a table's rows, or for a query result.
    ExportFrom(ObjRef, ExportSource),
    Import(u64, String, Option<String>),
    Dump(u64, String, bool),
    /// Dump in the server's own format (PostgreSQL `.dump`, SQL Server `.bak`).
    DumpArchive(u64, String, ArchivePart),
    /// Pick an archive dump and restore it into the database.
    RestoreArchive(u64, String),
    /// Ask before restoring the archive at this path into the database.
    RestoreArchiveFrom(u64, String, String),
    RunFile(u64, String),
    NewBackup(u64, String),
    RestoreBackup(ObjRef),
    DeleteBackup(ObjRef),
    // window
    Confirmed(Confirm),
    CloseTab(usize),
    /// Closes the work tabs with these ids (Close Others / to the Right / All).
    CloseTabs(Vec<u64>),
    Activate(usize),
    /// A work tab dragged from one position to another (numbered like `Activate`).
    MoveTab(usize, usize),
    Alert(String, String),
    Status(String),
    SetTheme(ThemePref),
    ShowAbout,
    // AI assistant
    /// Shows or hides the chat panel.
    AiToggle,
    /// Sends what is typed in the chat.
    AiSend,
    /// Clears the conversation; the next message picks the target again.
    AiNew,
    AiStop,
    /// Opens SQL from an answer in a new query tab.
    AiOpenSql(String),
    /// The user answered the AI's proposed change: OK (true) opens it in an editor.
    AiChangeAnswer(bool),
    /// Attaches an image file to the next chat message.
    AiAttachFile(std::path::PathBuf),
    /// Attaches a pasted picture to the next chat message.
    AiAttachPixels(std::sync::Arc<eframe::egui::ColorImage>),
    AiRemoveAttachment(usize),
    /// Opens a file picker for images to attach.
    AiPickImages,
    /// Fetches the models the AI backend offers, for the chat's picker.
    AiLoadModels,
    /// The model the AI uses from the next message; empty = the backend's default.
    AiSetModel(String),
    ShowAiSettings,
    SaveAiSettings(AiConfig),
    TestAi(AiConfig),
}

/// Destructive actions waiting for the user's OK.
pub enum Confirm {
    DropTables(u64, String, Vec<String>, RelationKind),
    DropDb(u64, String),
    DeleteConn(u64),
    Truncate(ObjRef),
    DeleteQuery(ObjRef),
    DeleteBackup(ObjRef),
    RestoreBackup(ObjRef),
    /// (connection, database, archive file).
    RestoreArchive(u64, String, String),
    DropRoutine(ObjRef, RoutineInfo),
    CloseDirtyTab(usize),
    CloseDirtyTabs(Vec<u64>),
    /// Server Monitor tab id.
    StartRecording(u64),
    /// Connection id: Stop a recording DBZ left on when it closed.
    StopLeftover(u64),
}
