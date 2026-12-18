//! SQL Server: an Extended Events session (`dbz_monitor`) with batches, RPCs, statements
//! inside procedures, functions and triggers, module ends, errors and logins, kept in a
//! ring buffer that each read shreds from its XML.

use super::{cell, millis, Recorder, StartPlan, Taken};
use crate::domain::{ActivityEvent, EventKind, ResultSet};

const DROP_SESSION: &str = "IF EXISTS (SELECT 1 FROM sys.server_event_sessions WHERE name = 'dbz_monitor') DROP EVENT SESSION [dbz_monitor] ON SERVER";
const ACTIONS: &str = "ACTION(package0.event_sequence, sqlserver.session_id, sqlserver.username, sqlserver.client_hostname, sqlserver.client_app_name, sqlserver.database_name)";
const EVENTS: [&str; 7] = ["sql_batch_completed", "rpc_completed", "sp_statement_completed", "module_end", "error_reported", "login", "logout"];

#[derive(Default)]
pub(super) struct MssqlRecorder {
    spid: String,
    /// The `event_sequence` of the last event read; 0 before the first read.
    last_seq: i64,
}

impl MssqlRecorder {
    fn create_session(&self) -> String {
        let not_me = format!("[sqlserver].[session_id] <> {}", self.spid);
        let events: Vec<String> = EVENTS
            .iter()
            .map(|e| {
                let filter = if *e == "error_reported" { format!("{} AND [severity] >= 11", not_me) } else { not_me.clone() };
                format!("ADD EVENT sqlserver.{}({} WHERE ({}))", e, ACTIONS, filter)
            })
            .collect();
        format!(
            "CREATE EVENT SESSION [dbz_monitor] ON SERVER {} ADD TARGET package0.ring_buffer WITH (MAX_DISPATCH_LATENCY = 1 SECONDS, STARTUP_STATE = OFF)",
            events.join(", ")
        )
    }
}

/// One event per row: sequence, time, name, session, user, database, object, object type,
/// duration (µs), text.
fn read_sql(after: i64) -> String {
    let action = |name: &str, ty: &str| format!("e.value('(action[@name=\"{}\"]/value)[1]', '{}')", name, ty);
    let data = |name: &str, ty: &str| format!("e.value('(data[@name=\"{}\"]/value)[1]', '{}')", name, ty);
    let seq = action("event_sequence", "bigint");
    format!(
        "SELECT {seq}, CONVERT(varchar(23), DATEADD(minute, DATEDIFF(minute, GETUTCDATE(), GETDATE()), e.value('@timestamp', 'datetime2')), 121), \
         e.value('@name', 'nvarchar(60)'), {session}, {user}, {db}, {object}, e.value('(data[@name=\"object_type\"]/text)[1]', 'nvarchar(60)'), {duration}, \
         COALESCE({batch}, {statement}, {message}) \
         FROM (SELECT CAST(t.target_data AS xml) AS x FROM sys.dm_xe_session_targets t JOIN sys.dm_xe_sessions s ON s.address = t.event_session_address \
         WHERE s.name = 'dbz_monitor' AND t.target_name = 'ring_buffer') d CROSS APPLY d.x.nodes('/RingBufferTarget/event') n(e) \
         WHERE {seq} > {after} ORDER BY 1",
        session = action("session_id", "int"),
        user = action("username", "nvarchar(256)"),
        db = action("database_name", "nvarchar(256)"),
        object = data("object_name", "nvarchar(256)"),
        duration = data("duration", "bigint"),
        batch = data("batch_text", "nvarchar(max)"),
        statement = data("statement", "nvarchar(max)"),
        message = data("message", "nvarchar(max)"),
    )
}

fn event(rs: &ResultSet, i: usize) -> ActivityEvent {
    let (name, object_type) = (cell(rs, i, 2), cell(rs, i, 7));
    let kind = match name {
        "sql_batch_completed" | "rpc_completed" => EventKind::Query,
        "sp_statement_completed" | "module_end" if object_type.to_ascii_uppercase().contains("TRIG") => EventKind::Trigger,
        "sp_statement_completed" | "module_end" => EventKind::Function,
        "error_reported" => EventKind::Error,
        "login" | "logout" => EventKind::Connect,
        _ => EventKind::Server,
    };
    let text = match (name, cell(rs, i, 9)) {
        ("login" | "logout", "") => name.to_string(),
        (_, text) => text.to_string(),
    };
    ActivityEvent {
        session: cell(rs, i, 3).to_string(),
        user: cell(rs, i, 4).to_string(),
        database: cell(rs, i, 5).to_string(),
        object: cell(rs, i, 6).to_string(),
        duration_ms: cell(rs, i, 8).parse::<f64>().ok().map(|us| us / 1000.0),
        ..ActivityEvent::new(kind, &millis(cell(rs, i, 1)), text)
    }
}

impl Recorder for MssqlRecorder {
    fn probe(&self) -> Vec<String> {
        vec!["SELECT @@SPID, HAS_PERMS_BY_NAME(NULL, NULL, 'ALTER ANY EVENT SESSION'), HAS_PERMS_BY_NAME(NULL, NULL, 'VIEW SERVER STATE')".into()]
    }

    fn plan(&mut self, probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        let rs = probe.first().and_then(|r| r.as_ref().ok()).ok_or("Could not read the session's permissions.")?;
        if cell(rs, 0, 1) != "1" || cell(rs, 0, 2) != "1" {
            return Err(self.rights().into());
        }
        self.spid = cell(rs, 0, 0).to_string();
        let run = vec![DROP_SESSION.into(), self.create_session(), "ALTER EVENT SESSION [dbz_monitor] ON SERVER STATE = START".into()];
        Ok(StartPlan { run, restore: vec![DROP_SESSION.into()], warnings: vec![] })
    }

    fn read(&self) -> Vec<String> {
        vec![read_sql(self.last_seq)]
    }

    fn take(&mut self, sets: &[ResultSet]) -> Taken {
        let Some(rs) = sets.first() else { return Taken::default() };
        let first = rs.rows.first().map(|_| cell(rs, 0, 0).parse::<i64>().unwrap_or(0));
        let mut warnings = vec![];
        // The ring buffer drops its oldest events when full: a jump in the sequence shows how many.
        if let Some(lost) = first.map(|f| f - self.last_seq - 1).filter(|n| *n > 0 && self.last_seq > 0) {
            warnings.push(format!("{} events were lost: the server is too busy for the ring buffer.", lost));
        }
        if let Some(last) = rs.rows.len().checked_sub(1) {
            self.last_seq = cell(rs, last, 0).parse().unwrap_or(self.last_seq);
        }
        Taken { events: (0..rs.rows.len()).map(|i| event(rs, i)).collect(), warnings }
    }

    fn rights(&self) -> &'static str {
        "Recording on SQL Server needs ALTER ANY EVENT SESSION and VIEW SERVER STATE."
    }
}
