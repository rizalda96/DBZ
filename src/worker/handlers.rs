//! Turns one request into one reply.

use std::time::{Duration, Instant, SystemTime};

use super::ai_reads::ai_read;
use super::recording;
use super::protocol::{PageQuery, Purpose, Req, Resp, TablePage};
use crate::db::{DbError, Driver};
use crate::domain::{first_cell, ConnConfig, ResultSet, ScriptRun, StatementRun};
use crate::sql::{column_values, filtered_select, Explain};
use crate::transfer;

/// How many values the filter's value dialog offers.
const SUGGESTED_VALUES: usize = 200;

/// What a worker keeps between requests.
#[derive(Default)]
pub(super) struct State {
    /// The database in which a query tab set the search path and left it set: a reset
    /// right after the script would be the session's last statement, and the Server
    /// Monitor would show it instead of the user's query. Reset before the next request.
    schema_left: Option<String>,
    /// The Server Monitor's recording, on its worker.
    recording: Option<recording::Active>,
}

pub(super) fn handle(d: &mut dyn Driver, cfg: &ConnConfig, state: &mut State, req: Req) -> Resp {
    reset_schema(d, state, &req);
    match req {
        Req::Connect => Resp::Connected { version: version(d, cfg) },
        Req::Databases => Resp::Databases(d.databases()),
        Req::Tables(db) => {
            let r = d.tables(&db);
            Resp::Tables(db, r)
        }
        Req::Routines(db) => {
            let r = d.routines(&db);
            Resp::Routines(db, r)
        }
        Req::Schemas(db) => {
            let r = d.schemas(&db);
            Resp::Schemas(db, r)
        }
        Req::Columns { db, table } => {
            let result = d.columns(&db, &table);
            Resp::Columns { db, table, result }
        }
        Req::TableParts { db, table } => {
            let result = d.table_parts(&db, &table);
            Resp::TableParts { db, table, result }
        }
        Req::IndexChoices(db) => {
            let r = d.index_choices(&db);
            Resp::IndexChoices(db, r)
        }
        Req::RefColumns { db, schema, table } => {
            let result = d.ref_columns(&db, &schema, &table);
            Resp::RefColumns { db, schema, table, result }
        }
        Req::Ddl { db, table, is_view } => {
            let result = d.ddl(&db, &table, is_view);
            Resp::Ddl { db, table, result }
        }
        Req::ViewSource { db, view } => {
            let result = d.ddl(&db, &view, true);
            Resp::ViewSource { db, view, result }
        }
        Req::RoutineSource { db, routine } => {
            let result = d.routine_ddl(&db, &routine);
            Resp::RoutineSource { db, name: routine.key(), result }
        }
        Req::Query { tab, db, schema, sql, explain } => {
            if d.dialect().use_schema(&schema).is_some() {
                state.schema_left = Some(db.clone());
            }
            run_script(d, tab, (&db, &schema), (&sql, explain))
        }
        Req::TableData { tab, db, page } => table_page(d, tab, &db, &page),
        Req::ColumnValues { tab, db, table, column } => {
            let sql = column_values(d.dialect(), &table, &column, SUGGESTED_VALUES);
            let result = d.first_set(&db, &sql).map(|rs| rs.rows.into_iter().filter_map(|r| r.into_iter().next().flatten()).collect());
            Resp::ColumnValues { tab, column, result }
        }
        Req::Exec { tab, db, stmts, purpose } => {
            let result = exec(d, &db, &stmts, &purpose);
            Resp::Exec { tab, db, result, purpose }
        }
        Req::DbChoices => Resp::DbChoices(d.db_choices()),
        Req::CreateDatabase { name, script } => {
            let result = exec_all(d, "", &script.server).and_then(|n| Ok(n + exec_all(d, &name, &script.inside)?));
            Resp::Exec { tab: 0, db: String::new(), result, purpose: Purpose::Other("database".into()) }
        }
        Req::Export { db, opts } => Resp::Task(transfer::export(d, &db, &opts)),
        Req::Import { db, opts } => Resp::Task(transfer::import(d, &db, &opts)),
        Req::Dump { db, path, data } => Resp::Task(transfer::dump(d, cfg, &db, &path, data)),
        Req::RunFile { db, path, continue_on_error } => Resp::Task(transfer::run_file(d, &db, &path, continue_on_error)),
        Req::DumpArchive { db, path, part } => Resp::Task(transfer::dump_archive(d, cfg, &db, &path, part)),
        Req::RestoreArchive { db, path } => Resp::Task(transfer::restore_archive(d, cfg, &db, &path)),
        Req::Users => Resp::Users(d.users()),
        Req::Processes { hide_empty } => {
            let sql = d.dialect().process_list(hide_empty);
            Resp::Processes(d.first_set("", &sql))
        }
        Req::RecordStart(mode) => Resp::RecordStarted(recording::start(d, &mut state.recording, crate::recording::recorder_for(cfg.kind, mode))),
        Req::RecordRead => Resp::Recorded(recording::read(d, &mut state.recording)),
        Req::RecordStop(steps) => Resp::RecordStopped(recording::stop(d, &mut state.recording, &steps)),
        Req::AiRead { db, schema, read } => Resp::AiRead(ai_read(d, &db, &schema, read)),
    }
}

fn version(d: &mut dyn Driver, cfg: &ConnConfig) -> String {
    let sql = d.dialect().version_query();
    d.query(&cfg.initial_db, sql).ok().and_then(|sets| first_cell(&sets)).unwrap_or_default()
}

/// Runs an editor script in `db`, with unqualified names resolving in `schema` first
/// (when the server has schemas and one is chosen); with `explain`, gets the plans instead.
fn run_script(d: &mut dyn Driver, tab: u64, (db, schema): (&str, &str), (sql, explain): (&str, bool)) -> Resp {
    let (started, start) = (SystemTime::now(), Instant::now());
    let dialect = d.dialect();
    let use_schema = dialect.use_schema(schema);
    let ran = match use_schema.as_deref().map(|set| (set, d.query(db, set))) {
        Some((set, Err(e))) if !explain && aborted(&e) => run_after_abort(d, db, sql, set, start),
        Some((set, Err(e))) => Ran::stopped_at(set, e, start.elapsed()),
        _ if explain => explain_statements(d, db, sql),
        _ => run_statements(d, db, sql),
    };
    let run = ScriptRun { statements: ran.runs, started, elapsed: start.elapsed() };
    Resp::Query { tab, results: ran.sets, error: ran.error, run }
}

/// Undoes the search path a query tab left set, unless `req` is another script in the
/// same database that sets its own.
fn reset_schema(d: &mut dyn Driver, state: &mut State, req: &Req) {
    let Some(db) = state.schema_left.take() else { return };
    let sets_own = matches!(req, Req::Query { db: q, schema, .. } if *q == db && d.dialect().use_schema(schema).is_some());
    match d.dialect().reset_schema() {
        Some(_) if sets_own => state.schema_left = Some(db),
        // A reset can only fail inside a transaction the script left aborted, and then
        // the request fails with that error itself.
        Some(reset) => {
            let _ = d.query(&db, reset);
        }
        None => {}
    }
}

/// PostgreSQL refusing everything but the end of a transaction an earlier error broke.
fn aborted(e: &DbError) -> bool {
    e.to_string().contains("current transaction is aborted")
}

/// The schema couldn't be set because the session's transaction is aborted, which also
/// means nothing but ROLLBACK / COMMIT can run: so the script's first statement runs as
/// it is (the ROLLBACK that ends the broken transaction, or the error the user needs to
/// see), then the schema is set and the rest runs in it.
fn run_after_abort(d: &mut dyn Driver, db: &str, sql: &str, set: &str, start: Instant) -> Ran {
    let mut pieces = d.dialect().split_script(sql).into_iter();
    let Some(first) = pieces.next() else {
        return Ran::stopped_at(set, DbError::Query("current transaction is aborted".into()), start.elapsed());
    };
    let mut ran = run_pieces(d, db, vec![first]);
    if ran.error.is_some() {
        return ran;
    }
    let at = Instant::now();
    if let Err(e) = d.query(db, set) {
        let stopped = Ran::stopped_at(set, e, at.elapsed());
        ran.runs.extend(stopped.runs);
        ran.error = stopped.error;
        return ran;
    }
    let rest = run_pieces(d, db, pieces.collect());
    ran.sets.extend(rest.sets);
    ran.runs.extend(rest.runs);
    ran.error = rest.error;
    ran
}

/// What running a script's statements gave: every result set, the statement that
/// failed (the run stops there) and how each statement went.
#[derive(Default)]
pub(super) struct Ran {
    pub sets: Vec<ResultSet>,
    pub error: Option<(String, DbError)>,
    pub runs: Vec<StatementRun>,
}

impl Ran {
    /// Nothing ran: `stmt` failed first.
    fn stopped_at(stmt: &str, e: DbError, elapsed: Duration) -> Self {
        Ran { sets: vec![], runs: vec![StatementRun::failed(stmt, e.to_string(), elapsed)], error: Some((stmt.to_string(), e)) }
    }
}

/// Runs each statement (or batch) of a script, stopping at the first error.
fn run_statements(d: &mut dyn Driver, db: &str, sql: &str) -> Ran {
    let pieces = d.dialect().split_script(sql);
    run_pieces(d, db, pieces)
}

/// The plans of a script's statements, in the server's own way of asking for them.
pub(super) fn explain_statements(d: &mut dyn Driver, db: &str, sql: &str) -> Ran {
    let dialect = d.dialect();
    let (on, off) = match dialect.explain() {
        Explain::Prefix(p) => return run_pieces(d, db, dialect.split_script(sql).into_iter().map(|s| format!("{}{}", p, s)).collect()),
        Explain::Session { on, off } => (on, off),
    };
    let start = Instant::now();
    if let Err(e) = d.query(db, on) {
        return Ran::stopped_at(on, e, start.elapsed());
    }
    let out = run_statements(d, db, sql);
    // Plans stay on for the session until this runs, so it runs even after an error;
    // a failure here shows on the next query anyway.
    let _ = d.query(db, off);
    out
}

fn run_pieces(d: &mut dyn Driver, db: &str, pieces: Vec<String>) -> Ran {
    let mut ran = Ran::default();
    for stmt in pieces {
        let start = Instant::now();
        let result = d.query(db, &stmt);
        let elapsed = start.elapsed();
        match result {
            Ok(sets) => {
                ran.runs.push(StatementRun::done(&stmt, &sets, elapsed));
                ran.sets.extend(label_sets(sets, &stmt));
            }
            Err(e) => {
                ran.runs.push(StatementRun::failed(&stmt, e.to_string(), elapsed));
                ran.error = Some((stmt, e));
                return ran;
            }
        }
    }
    ran
}

/// Tags every set with its statement; a statement with no sets still gets one.
fn label_sets(mut sets: Vec<ResultSet>, stmt: &str) -> Vec<ResultSet> {
    if sets.is_empty() {
        sets.push(ResultSet::default());
    }
    for s in &mut sets {
        s.statement = stmt.to_string();
    }
    sets
}

fn table_page(d: &mut dyn Driver, tab: u64, db: &str, page: &PageQuery) -> Resp {
    let start = Instant::now();
    let dialect = d.dialect();
    let mut sql = filtered_select(dialect, &page.table, &page.filter, page.order.as_ref());
    sql.push_str(&dialect.page_clause(page.order.is_some(), page.limit, page.offset));
    let filter = page.filter.trim();
    let where_ = if filter.is_empty() { String::new() } else { format!(" WHERE {}", filter) };
    let count_sql = format!("SELECT COUNT(*) FROM {}{}", dialect.quote_ident(&page.table), where_);
    let result = fetch_page(d, db, &page.table, &sql, &count_sql);
    Resp::TableData { tab, result, sql, elapsed: start.elapsed() }
}

fn fetch_page(d: &mut dyn Driver, db: &str, table: &str, sql: &str, count_sql: &str) -> Result<TablePage, DbError> {
    let fields = d.columns(db, table)?;
    let rs = d.first_set(db, sql)?;
    let total = d.query(db, count_sql).ok().and_then(|sets| first_cell(&sets)).and_then(|s| s.parse().ok());
    Ok((fields, rs, total))
}

/// Runs statements in order; grid saves of several rows run in one transaction.
fn exec(d: &mut dyn Driver, db: &str, stmts: &[String], purpose: &Purpose) -> Result<u64, DbError> {
    // A server may reject BEGIN/COMMIT/ROLLBACK (e.g. tables without transactions).
    // That must not block the save, so those replies are deliberately ignored and the
    // statements' own results decide success.
    let transactional = *purpose == Purpose::SaveData && stmts.len() > 1;
    if transactional {
        let begin = d.dialect().begin_transaction();
        let _ = d.query(db, begin);
    }
    let result = exec_all(d, db, stmts);
    if transactional {
        let _ = d.query(db, if result.is_err() { "ROLLBACK" } else { "COMMIT" });
    }
    result
}

fn exec_all(d: &mut dyn Driver, db: &str, stmts: &[String]) -> Result<u64, DbError> {
    let mut total = 0;
    for s in stmts {
        let sets = d.query(db, s).map_err(|e| DbError::Query(format!("{}\n\nStatement:\n{}", e, s)))?;
        total += sets.iter().map(|x| x.affected).sum::<u64>();
    }
    Ok(total)
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod tests;
