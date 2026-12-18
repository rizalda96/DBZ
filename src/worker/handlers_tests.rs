//! Running a script in a PostgreSQL session whose transaction an earlier error broke.

use super::{handle, State};
use crate::worker::{PageQuery, Req, Resp};
use crate::db::{DbError, Driver};
use crate::domain::{ConnConfig, DbKind, FieldDef, ResultSet, RoutineInfo, TableInfo, TableParts};
use crate::sql::{Dialect, PgDialect};

static PG: PgDialect = PgDialect;
const ABORTED: &str = "ERROR: current transaction is aborted, commands ignored until end of transaction block";

/// A session like PostgreSQL's: while `aborted`, everything but ROLLBACK / COMMIT fails;
/// a statement equal to `fail` breaks the transaction it runs in.
struct Session {
    log: Vec<String>,
    aborted: bool,
    in_txn: bool,
    fail: Option<&'static str>,
}

impl Driver for Session {
    fn query(&mut self, _db: &str, sql: &str) -> Result<Vec<ResultSet>, DbError> {
        self.log.push(sql.to_string());
        let word = sql.trim().trim_end_matches(';').to_ascii_uppercase();
        if matches!(word.as_str(), "ROLLBACK" | "COMMIT") {
            (self.aborted, self.in_txn) = (false, false);
            return Ok(vec![ResultSet::default()]);
        }
        if self.aborted {
            return Err(DbError::Query(ABORTED.into()));
        }
        if word == "BEGIN" {
            self.in_txn = true;
        }
        if self.fail == Some(sql.trim()) {
            self.aborted = self.in_txn;
            return Err(DbError::Query("ERROR: boom".into()));
        }
        Ok(vec![ResultSet::default()])
    }
    fn databases(&mut self) -> Result<Vec<String>, DbError> {
        Ok(vec![])
    }
    fn tables(&mut self, _db: &str) -> Result<Vec<TableInfo>, DbError> {
        Ok(vec![])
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

/// Runs `sql` as the editor does, in schema `public`; the error, if any.
fn run(d: &mut Session, sql: &str) -> Option<String> {
    let cfg = ConnConfig::blank(1, DbKind::PostgreSql);
    let req = Req::Query { tab: 1, db: "db".into(), schema: "public".into(), sql: sql.into(), explain: false };
    match handle(d, &cfg, &mut State::default(), req) {
        Resp::Query { error, .. } => error.map(|(stmt, e)| format!("{stmt}: {e}")),
        _ => panic!("not a query reply"),
    }
}

#[test]
fn a_rollback_ends_a_transaction_an_earlier_run_broke() {
    let mut d = Session { log: vec![], aborted: false, in_txn: false, fail: Some("UPDATE t SET a = 1") };
    let first = run(&mut d, "BEGIN;\nUPDATE t SET a = 1;\nCOMMIT;");
    assert!(first.is_some_and(|e| e.contains("boom")));
    assert!(d.aborted, "the failed run left the transaction broken");
    d.log.clear();
    let second = run(&mut d, "ROLLBACK;\n\nBEGIN;\nSET LOCAL lock_timeout = '10s';\nCOMMIT;");
    assert_eq!(second, None);
    assert!(!d.aborted);
    // The rest ran in the editor's schema.
    let set = r#"SET search_path TO "public""#;
    assert_eq!(d.log.iter().filter(|s| s.as_str() == set).count(), 2, "{:?}", d.log);
    let rollback = d.log.iter().position(|s| s.starts_with("ROLLBACK")).expect("rollback ran");
    let begin = d.log.iter().position(|s| s.starts_with("BEGIN")).expect("begin ran");
    assert!(rollback < begin && d.log[rollback + 1] == set, "{:?}", d.log);
}

#[test]
fn other_statements_in_a_broken_transaction_still_report_why() {
    let mut d = Session { log: vec![], aborted: true, in_txn: true, fail: None };
    let e = run(&mut d, "SELECT 1;\nROLLBACK;").expect("an error");
    assert!(e.starts_with("SELECT 1") && e.contains("current transaction is aborted"), "{e}");
}

#[test]
fn the_process_list_asks_the_server_for_its_sessions() {
    let mut d = Session { log: vec![], aborted: false, in_txn: false, fail: None };
    let cfg = ConnConfig::blank(1, DbKind::PostgreSql);
    assert!(matches!(handle(&mut d, &cfg, &mut State::default(), Req::Processes { hide_empty: true }), Resp::Processes(Ok(_))));
    assert_eq!(d.log, [PG.process_list(true)]);
}

/// The Server Monitor shows a session's last statement, so that is the user's query
/// until other work on the connection needs the search path back.
#[test]
fn the_search_path_is_reset_when_other_work_comes_not_after_the_query() {
    let mut d = Session { log: vec![], aborted: false, in_txn: false, fail: None };
    let (cfg, mut state) = (ConnConfig::blank(1, DbKind::PostgreSql), State::default());
    let query = |sql: &str| Req::Query { tab: 1, db: "db".into(), schema: "public".into(), sql: sql.into(), explain: false };
    handle(&mut d, &cfg, &mut state, query("SELECT 1"));
    assert!(d.log.last().is_some_and(|s| s.starts_with("SELECT 1")), "{:?}", d.log);
    handle(&mut d, &cfg, &mut state, query("SELECT 2"));
    assert!(d.log.last().is_some_and(|s| s.starts_with("SELECT 2")), "{:?}", d.log);
    handle(&mut d, &cfg, &mut state, Req::TableData { tab: 2, db: "db".into(), page: PageQuery { table: "t".into(), filter: String::new(), order: None, limit: 10, offset: 0 } });
    let reset = d.log.iter().position(|s| s == "RESET search_path").expect("a reset");
    assert_eq!(d.log.iter().filter(|s| *s == "RESET search_path").count(), 1, "{:?}", d.log);
    assert!(d.log[reset - 1].starts_with("SELECT 2") && d.log.len() > reset + 1, "before the page, after the query: {:?}", d.log);
}
