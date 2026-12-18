//! The monitor worker's recording with a scripted recorder on a fake server.

use super::{read, start, stop};
use crate::db::{DbError, Driver};
use crate::domain::{ActivityEvent, EventKind, FieldDef, ResultSet, RoutineInfo, TableInfo, TableParts};
use crate::recording::{Recorder, StartPlan, Taken};
use crate::sql::{Dialect, PgDialect};

static PG: PgDialect = PgDialect;

/// Logs every statement; `fail` lists the statements the server refuses.
#[derive(Default)]
struct Server {
    log: Vec<String>,
    fail: Vec<&'static str>,
    tables_asked: Vec<String>,
}

impl Driver for Server {
    fn query(&mut self, _db: &str, sql: &str) -> Result<Vec<ResultSet>, DbError> {
        self.log.push(sql.to_string());
        if self.fail.contains(&sql) {
            return Err(DbError::Query("permission denied".into()));
        }
        Ok(vec![ResultSet::default()])
    }
    fn databases(&mut self) -> Result<Vec<String>, DbError> {
        Ok(vec![])
    }
    fn tables(&mut self, db: &str) -> Result<Vec<TableInfo>, DbError> {
        self.tables_asked.push(db.to_string());
        Ok(vec![TableInfo { name: "v_sales".into(), is_view: true, ..Default::default() }, TableInfo { name: "orders".into(), ..Default::default() }])
    }
    fn routines(&mut self, _db: &str) -> Result<Vec<RoutineInfo>, DbError> {
        Ok(vec![])
    }
    fn columns(&mut self, _db: &str, _table: &str) -> Result<Vec<FieldDef>, DbError> {
        Ok(vec![])
    }
    fn ddl(&mut self, _db: &str, _table: &str, _is_view: bool) -> Result<String, DbError> {
        Ok(String::new())
    }
    fn routine_ddl(&mut self, _db: &str, _routine: &RoutineInfo) -> Result<String, DbError> {
        Ok(String::new())
    }
    fn table_parts(&mut self, _db: &str, _table: &str) -> Result<TableParts, DbError> {
        Ok(TableParts::default())
    }
    fn ref_columns(&mut self, _db: &str, _schema: &str, _table: &str) -> Result<Vec<String>, DbError> {
        Ok(vec![])
    }
    fn users(&mut self) -> Result<ResultSet, DbError> {
        Ok(ResultSet::default())
    }
    fn dialect(&self) -> &'static dyn Dialect {
        &PG
    }
}

/// Turns on with `run`, puts back with `restore`; every read finds one query in `sales`.
struct Scripted;

impl Recorder for Scripted {
    fn probe(&self) -> Vec<String> {
        vec!["probe".into()]
    }
    fn plan(&mut self, _probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        Ok(StartPlan { run: vec!["on 1".into(), "on 2".into(), "on 3".into()], restore: vec!["off 1".into(), "off 2".into()], warnings: vec![] })
    }
    fn read(&self) -> Vec<String> {
        vec!["read".into()]
    }
    fn take(&mut self, _sets: &[ResultSet]) -> Taken {
        let q = ActivityEvent { database: "sales".into(), ..ActivityEvent::new(EventKind::Query, "2026-12-18 10:00:00.000", "select * from v_sales") };
        Taken { events: vec![q], warnings: vec![] }
    }
    fn rights(&self) -> &'static str {
        "Recording needs the right to record."
    }
}

#[test]
fn a_refused_step_restores_what_ran_and_names_the_rights() {
    let mut d = Server { fail: vec!["on 2"], ..Default::default() };
    let mut active = None;
    let e = start(&mut d, &mut active, Box::new(Scripted)).unwrap_err().to_string();
    assert!(e.contains("permission denied") && e.contains("the right to record"), "{e}");
    assert_eq!(d.log, vec!["probe", "on 1", "on 2", "off 1", "off 2"]);
    assert!(active.is_none());
}

#[test]
fn reading_before_start_says_so() {
    let e = read(&mut Server::default(), &mut None).unwrap_err().to_string();
    assert!(e.contains("Not recording"), "{e}");
}

#[test]
fn views_are_looked_up_once_per_database() {
    let mut d = Server::default();
    let mut active = None;
    let started = start(&mut d, &mut active, Box::new(Scripted)).unwrap();
    assert_eq!(started.restore, vec!["off 1", "off 2"]);
    let first = read(&mut d, &mut active).unwrap();
    assert_eq!(first.events.iter().map(|e| e.kind).collect::<Vec<_>>(), vec![EventKind::Query, EventKind::View]);
    read(&mut d, &mut active).unwrap();
    assert_eq!(d.tables_asked, vec!["sales"]);
}

#[test]
fn stop_runs_every_step_and_reports_the_failed_ones() {
    let mut d = Server { fail: vec!["off 2"], ..Default::default() };
    let mut active = None;
    start(&mut Server::default(), &mut active, Box::new(Scripted)).unwrap();
    let steps: Vec<String> = ["off 1", "off 2", "off 3"].map(String::from).to_vec();
    let failed = stop(&mut d, &mut active, &steps);
    assert_eq!(d.log, steps);
    assert_eq!(failed.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), vec!["off 2"]);
    assert!(active.is_none());
}

