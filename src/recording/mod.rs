//! The Server Monitor's recording, without a database connection: what to run on each
//! server to turn its own logging on and off, and how to read what it logged back into
//! [`ActivityEvent`]s; or, in [`Mode::Live`], what it already shows about its sessions.
//! Each server and mode is a [`Recorder`] strategy; [`recorder_for`] picks one.
//! The worker runs the statements; nothing here talks to a server.

mod live;
mod mssql;
mod mysql;
mod mysql_live;
mod mysql_rows;
mod pg_csv;
mod postgres;
mod views;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod mssql_tests;
#[cfg(test)]
mod mysql_tests;
#[cfg(test)]
mod pg_tests;

pub use views::tag_views;

use crate::domain::{ActivityEvent, DbKind, ResultSet};

/// What Start changes on the server, and how Stop puts it back.
#[derive(Debug, Default)]
pub struct StartPlan {
    /// Run in order; a failure stops Start and runs `restore`.
    pub run: Vec<String>,
    /// Run in order by Stop, also after a crash: kept by the app.
    pub restore: Vec<String>,
    /// What will not be recorded, and how to change that.
    pub warnings: Vec<String>,
}

/// The events of one read, and anything that went missing.
#[derive(Debug, Default)]
pub struct Taken {
    pub events: Vec<ActivityEvent>,
    pub warnings: Vec<String>,
}

pub trait Recorder: Send {
    /// Statements run before Start, each answered on its own: a failure is not fatal
    /// here, `plan` decides.
    fn probe(&self) -> Vec<String>;
    /// What Start changes, from the probe answers (the first set of each, or its error).
    fn plan(&mut self, probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String>;
    /// The statements of one read, run in order; all must succeed.
    fn read(&self) -> Vec<String>;
    /// The first set of each `read` statement (an empty set when it gave none) into new
    /// events; moves past what was read.
    fn take(&mut self, sets: &[ResultSet]) -> Taken;
    /// The rights Start needs, for the error when the server refuses a step.
    fn rights(&self) -> &'static str;
}

/// How Start records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Reads what the server already shows about its sessions: changes nothing, needs
    /// no admin rights, misses what ran and finished between two reads.
    Live,
    /// Turns the server's own logging on until Stop: everything, triggers included.
    Full,
}

/// The recorder for a kind of server.
pub fn recorder_for(kind: DbKind, mode: Mode) -> Box<dyn Recorder> {
    match (mode, kind) {
        (Mode::Live, DbKind::PostgreSql) => Box::new(live::SampleRecorder::postgres()),
        (Mode::Live, DbKind::MySql | DbKind::MariaDb) => Box::new(mysql_live::MySqlLive::default()),
        (Mode::Live, DbKind::SqlServer) => Box::new(live::SampleRecorder::mssql()),
        (Mode::Full, DbKind::PostgreSql) => Box::new(postgres::PgRecorder::default()),
        (Mode::Full, DbKind::MySql | DbKind::MariaDb) => Box::new(mysql::MySqlRecorder::default()),
        (Mode::Full, DbKind::SqlServer) => Box::new(mssql::MssqlRecorder::default()),
    }
}

/// The text of a cell, empty for NULL or a missing cell.
fn cell(rs: &ResultSet, row: usize, col: usize) -> &str {
    rs.rows.get(row).and_then(|r| r.get(col)).and_then(|c| c.as_deref()).unwrap_or("")
}

/// The first 23 characters of a timestamp: `YYYY-MM-DD HH:MM:SS.mmm`.
fn millis(at: &str) -> String {
    at.chars().take(23).collect()
}
