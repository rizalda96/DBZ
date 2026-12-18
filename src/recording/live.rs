//! Live: what PostgreSQL and SQL Server already show about their sessions, read once a
//! second. Start changes nothing on the server and needs no admin rights; a statement
//! that ran and finished between two reads is not seen, nor is anything inside triggers.

use std::collections::{HashMap, HashSet};

use super::{cell, millis, Recorder, StartPlan, Taken};
use crate::domain::{ActivityEvent, EventKind, ResultSet};

/// Each session's latest statement. Columns, as every sample gives them: session, user,
/// database, key (when the statement started, as exact as the server has it), time
/// shown, duration in ms (once finished), statement.
const PG_SAMPLE: &str = "SELECT pid::text, usename, datname, to_char(query_start, 'YYYY-MM-DD HH24:MI:SS.US'), to_char(query_start, 'YYYY-MM-DD HH24:MI:SS.MS'), \
     CASE WHEN state <> 'active' THEN (EXTRACT(EPOCH FROM state_change - query_start) * 1000)::text END, query \
     FROM pg_stat_activity WHERE backend_type = 'client backend' AND pid <> pg_backend_pid() AND query_start IS NOT NULL AND COALESCE(query, '') <> ''";

const MSSQL_SAMPLE: &str = "SELECT CAST(s.session_id AS varchar(10)), s.login_name, DB_NAME(COALESCE(r.database_id, s.database_id)), \
     CONVERT(varchar(23), COALESCE(r.start_time, s.last_request_start_time), 121), CONVERT(varchar(23), COALESCE(r.start_time, s.last_request_start_time), 121), \
     CASE WHEN r.session_id IS NULL THEN DATEDIFF(millisecond, s.last_request_start_time, s.last_request_end_time) END, t.text \
     FROM sys.dm_exec_sessions s LEFT JOIN sys.dm_exec_requests r ON r.session_id = s.session_id \
     OUTER APPLY (SELECT TOP 1 c.most_recent_sql_handle FROM sys.dm_exec_connections c WHERE c.session_id = s.session_id) c \
     OUTER APPLY sys.dm_exec_sql_text(COALESCE(r.sql_handle, c.most_recent_sql_handle)) t \
     WHERE s.is_user_process = 1 AND s.session_id <> @@SPID AND t.text IS NOT NULL";

/// MySQL without `performance_schema`: only statements still running show, and with no
/// exact start the key stays empty, so a session repeating one statement shows it once.
pub(super) const MYSQL_SAMPLE: &str = "SELECT CAST(ID AS CHAR), USER, DB, '', DATE_FORMAT(NOW(3) - INTERVAL TIME SECOND, '%Y-%m-%d %H:%i:%s.%f'), NULL, INFO \
     FROM information_schema.PROCESSLIST WHERE ID <> CONNECTION_ID() AND INFO IS NOT NULL";

const PG_NOTE: &str = "Live shows the latest statement of each session, once a second. Statements that ran in between and triggers need Record everything.";
const MSSQL_NOTE: &str = "Live shows the latest statement of each session, once a second; without VIEW SERVER STATE only your own sessions. Statements that ran in between and triggers need Record everything.";

/// Reads one sample per read; a statement is new when its session shows another start
/// or another text than last time.
pub(super) struct SampleRecorder {
    sql: &'static str,
    note: &'static str,
    last: HashMap<String, (String, String)>,
}

impl SampleRecorder {
    pub(super) fn postgres() -> Self {
        SampleRecorder::new(PG_SAMPLE, PG_NOTE)
    }

    pub(super) fn mssql() -> Self {
        SampleRecorder::new(MSSQL_SAMPLE, MSSQL_NOTE)
    }

    pub(super) fn new(sql: &'static str, note: &'static str) -> Self {
        SampleRecorder { sql, note, last: HashMap::new() }
    }
}

impl Recorder for SampleRecorder {
    fn probe(&self) -> Vec<String> {
        vec![]
    }

    fn plan(&mut self, _probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        Ok(StartPlan { run: vec![], restore: vec![], warnings: vec![self.note.to_string()] })
    }

    fn read(&self) -> Vec<String> {
        vec![self.sql.to_string()]
    }

    fn take(&mut self, sets: &[ResultSet]) -> Taken {
        let Some(rs) = sets.first() else { return Taken::default() };
        let mut events = vec![];
        for i in 0..rs.rows.len() {
            let (session, now) = (cell(rs, i, 0), (cell(rs, i, 3).to_string(), cell(rs, i, 6).to_string()));
            if self.last.get(session) == Some(&now) {
                continue;
            }
            self.last.insert(session.to_string(), now);
            events.push(sampled(rs, i));
        }
        // A session that is gone may come back under the same id with the same statement.
        let present: HashSet<&str> = (0..rs.rows.len()).map(|i| cell(rs, i, 0)).collect();
        self.last.retain(|s, _| present.contains(s.as_str()));
        events.sort_by(|a, b| a.at.cmp(&b.at));
        Taken { events, warnings: vec![] }
    }

    fn rights(&self) -> &'static str {
        "Live needs only the right to read the server's session list."
    }
}

fn sampled(rs: &ResultSet, i: usize) -> ActivityEvent {
    ActivityEvent {
        session: cell(rs, i, 0).to_string(),
        user: cell(rs, i, 1).to_string(),
        database: cell(rs, i, 2).to_string(),
        duration_ms: cell(rs, i, 5).parse().ok(),
        ..ActivityEvent::new(EventKind::Query, &millis(cell(rs, i, 4)), cell(rs, i, 6))
    }
}
