//! MySQL / MariaDB: every statement and connection from `general_log` (as a table), and
//! with `performance_schema` the statements inside triggers and routines, and errors.

use std::collections::HashMap;

use super::mysql_rows::{general, history, history_sql, GENERAL_COLUMNS};
use super::{cell, Recorder, StartPlan, Taken};
use crate::domain::{DbKind, ResultSet};
use crate::sql::dialect_for;

const DROP_OURS: &str = "DROP TABLE IF EXISTS mysql.dbz_general_log_old, mysql.dbz_general_log_new";

#[derive(Default)]
pub(super) struct MySqlRecorder {
    own_thread: String,
    /// DBZ turned `general_log` on, so the table is DBZ's to empty while it reads.
    owns_log: bool,
    /// The statement history of `performance_schema` is read too.
    history: bool,
    /// The newest `event_time` read from a log DBZ does not own.
    last_time: String,
    /// Thread → last event id read from the history.
    seen: HashMap<String, u64>,
    /// Thread → its current database.
    dbs: HashMap<String, String>,
}

fn lit(s: &str) -> String {
    dialect_for(DbKind::MySql).str_literal(s)
}

impl MySqlRecorder {
    fn general_select(&self) -> String {
        if self.owns_log {
            // Rows from before Start can still be in the table DBZ turned the log on into.
            format!("SELECT {} FROM mysql.dbz_general_log_old WHERE event_time > {} AND thread_id <> {} ORDER BY event_time", GENERAL_COLUMNS, lit(&self.last_time), self.own_thread)
        } else {
            format!("SELECT {} FROM mysql.general_log WHERE event_time > {} AND thread_id <> {} ORDER BY event_time", GENERAL_COLUMNS, lit(&self.last_time), self.own_thread)
        }
    }

    /// Changes for `general_log`, `log_output` and the history consumer: (run, restore).
    fn changes(&self, log_output: &str, consumer: &str) -> (Vec<String>, Vec<String>) {
        let (mut run, mut restore) = (vec![DROP_OURS.to_string()], vec![]);
        if self.owns_log {
            run.push("SET GLOBAL general_log = 'ON'".into());
            restore.push("SET GLOBAL general_log = 'OFF'".into());
        }
        if !log_output.split(',').any(|s| s.trim().eq_ignore_ascii_case("TABLE")) {
            let new = if log_output.trim().eq_ignore_ascii_case("NONE") || log_output.trim().is_empty() { "TABLE".to_string() } else { format!("{},TABLE", log_output) };
            // Before general_log goes on, so its rows go to the table from the first one.
            run.insert(1, format!("SET GLOBAL log_output = {}", lit(&new)));
            restore.push(format!("SET GLOBAL log_output = {}", lit(log_output)));
        }
        if self.history && consumer.eq_ignore_ascii_case("NO") {
            run.push("UPDATE performance_schema.setup_consumers SET ENABLED = 'YES' WHERE NAME = 'events_statements_history_long'".into());
            restore.push("UPDATE performance_schema.setup_consumers SET ENABLED = 'NO' WHERE NAME = 'events_statements_history_long'".into());
        }
        if self.owns_log {
            restore.push("TRUNCATE TABLE mysql.general_log".into());
        }
        restore.push(DROP_OURS.into());
        (run, restore)
    }
}

impl Recorder for MySqlRecorder {
    fn probe(&self) -> Vec<String> {
        vec![
            "SELECT @@general_log, @@log_output, @@performance_schema, CONNECTION_ID(), DATE_FORMAT(NOW(6), '%Y-%m-%d %H:%i:%s.%f')".into(),
            "SELECT ENABLED FROM performance_schema.setup_consumers WHERE NAME = 'events_statements_history_long'".into(),
            "SELECT THREAD_ID, MAX(EVENT_ID) FROM performance_schema.events_statements_history_long GROUP BY THREAD_ID".into(),
            // Sessions opened before Start never log their Connect or Init DB.
            "SELECT ID, DB FROM information_schema.PROCESSLIST WHERE DB IS NOT NULL".into(),
        ]
    }

    fn plan(&mut self, probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        let answer = |i: usize| probe.get(i).and_then(|r| r.as_ref().ok());
        let vars = answer(0).ok_or("Could not read the server's settings.")?;
        self.owns_log = cell(vars, 0, 0) == "0";
        self.history = cell(vars, 0, 2) == "1" && answer(1).is_some();
        self.own_thread = cell(vars, 0, 3).to_string();
        self.last_time = cell(vars, 0, 4).to_string();
        if let Some(rs) = answer(2) {
            self.seen = (0..rs.rows.len()).map(|i| (cell(rs, i, 0).to_string(), cell(rs, i, 1).parse().unwrap_or(0))).collect();
        }
        if let Some(rs) = answer(3) {
            self.dbs = (0..rs.rows.len()).map(|i| (cell(rs, i, 0).to_string(), cell(rs, i, 1).to_string())).collect();
        }
        let consumer = answer(1).map(|rs| cell(rs, 0, 0)).unwrap_or("");
        let (run, restore) = self.changes(cell(vars, 0, 1), consumer);
        let mut warnings = vec![];
        if !self.history {
            warnings.push("Statements inside triggers and errors are not recorded: performance_schema is off (my.cnf: performance_schema=ON, then restart the server).".into());
        }
        if !self.owns_log {
            warnings.push("general_log was already on: it is read but not emptied, and reading it slows down as it grows.".into());
        }
        Ok(StartPlan { run, restore, warnings })
    }

    fn read(&self) -> Vec<String> {
        let mut sql = vec![];
        if self.owns_log {
            // The rows of the last read go now, so a read that failed halfway does not stop the next.
            sql.push("DROP TABLE IF EXISTS mysql.dbz_general_log_old".into());
            sql.push("CREATE TABLE IF NOT EXISTS mysql.dbz_general_log_new LIKE mysql.general_log".into());
            // Swapped in one statement, so no row is written to neither table.
            sql.push("RENAME TABLE mysql.general_log TO mysql.dbz_general_log_old, mysql.dbz_general_log_new TO mysql.general_log".into());
        }
        sql.push(self.general_select());
        if self.history {
            sql.push(history_sql(&self.own_thread, "events_statements_history_long", true));
        }
        sql
    }

    fn take(&mut self, sets: &[ResultSet]) -> Taken {
        // Where the general_log rows and the history are among the read's sets.
        let (log_at, history_at) = if self.owns_log { (3, 4) } else { (0, 1) };
        let empty = ResultSet::default();
        let log = sets.get(log_at).unwrap_or(&empty);
        if !self.owns_log && !log.rows.is_empty() {
            // The full microseconds, so the next read starts right after the last row.
            self.last_time = cell(log, log.rows.len() - 1, 0).to_string();
        }
        let mut events = general(log, &self.own_thread, &mut self.dbs);
        if self.history {
            events.extend(history(sets.get(history_at).unwrap_or(&empty), &self.own_thread, &mut self.seen));
        }
        events.sort_by(|a, b| a.at.cmp(&b.at));
        Taken { events, warnings: vec![] }
    }

    fn rights(&self) -> &'static str {
        "Recording on MySQL needs SUPER or SYSTEM_VARIABLES_ADMIN, SELECT, CREATE, DROP and ALTER on the mysql schema, and UPDATE on performance_schema.setup_consumers."
    }
}
