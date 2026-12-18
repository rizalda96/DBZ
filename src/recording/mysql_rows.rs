//! MySQL rows into events: `mysql.general_log` (every statement and connection) and
//! `performance_schema.events_statements_history_long` (statements inside triggers and
//! routines, and errors).

use std::collections::HashMap;

use super::{cell, millis};
use crate::domain::{ActivityEvent, EventKind, ResultSet};

/// The columns `general_log` is read with.
pub(super) const GENERAL_COLUMNS: &str = "DATE_FORMAT(event_time, '%Y-%m-%d %H:%i:%s.%f'), user_host, thread_id, command_type, CONVERT(argument USING utf8mb4)";

/// The events of a `general_log` read. `dbs` follows each session's current database,
/// which the log only shows when it connects or changes it.
pub(super) fn general(rs: &ResultSet, own: &str, dbs: &mut HashMap<String, String>) -> Vec<ActivityEvent> {
    (0..rs.rows.len()).filter(|&i| cell(rs, i, 2) != own).map(|i| general_row(rs, i, dbs)).collect()
}

fn general_row(rs: &ResultSet, i: usize, dbs: &mut HashMap<String, String>) -> ActivityEvent {
    let (thread, command, argument) = (cell(rs, i, 2), cell(rs, i, 3), cell(rs, i, 4));
    let user = cell(rs, i, 1).split('[').next().unwrap_or("").trim();
    if command == "Connect" {
        if let Some(db) = argument.split_once(" on ").and_then(|(_, rest)| rest.split(" using ").next()).filter(|d| !d.is_empty()) {
            dbs.insert(thread.to_string(), db.to_string());
        }
    }
    if command == "Init DB" {
        dbs.insert(thread.to_string(), argument.to_string());
    }
    let (kind, text) = match command {
        "Query" | "Execute" => (EventKind::Query, argument.to_string()),
        "Connect" => (EventKind::Connect, argument.to_string()),
        "Quit" => (EventKind::Connect, "Disconnected".to_string()),
        _ => (EventKind::Server, format!("{}: {}", command, argument).trim_end_matches([':', ' ']).to_string()),
    };
    let database = dbs.get(thread).cloned().unwrap_or_default();
    if command == "Quit" {
        dbs.remove(thread);
    }
    ActivityEvent { at: millis(cell(rs, i, 0)), kind, session: thread.to_string(), user: user.to_string(), database, text, ..Default::default() }
}

/// A `performance_schema` statement history read (`table`: `events_statements_history`
/// or `_history_long`), only the statements inside others and the errors when `nested_only`.
pub(super) fn history_sql(own: &str, table: &str, nested_only: bool) -> String {
    let which = if nested_only { "(h.NESTING_EVENT_TYPE = 'STATEMENT' OR h.ERRORS > 0) AND " } else { "h.SQL_TEXT IS NOT NULL AND " };
    format!(
        "SELECT h.THREAD_ID, h.EVENT_ID, t.PROCESSLIST_ID, t.PROCESSLIST_USER, h.CURRENT_SCHEMA, h.OBJECT_TYPE, h.OBJECT_NAME, h.TIMER_WAIT / 1000000000, h.SQL_TEXT, h.MYSQL_ERRNO, h.MESSAGE_TEXT, h.NESTING_EVENT_TYPE, \
         DATE_FORMAT(NOW(3) - INTERVAL ((c.TIMER_START - h.TIMER_START) DIV 1000000) MICROSECOND, '%Y-%m-%d %H:%i:%s.%f') \
         FROM performance_schema.{} h JOIN performance_schema.threads t USING (THREAD_ID) \
         CROSS JOIN (SELECT TIMER_START FROM performance_schema.events_statements_current WHERE THREAD_ID = (SELECT THREAD_ID FROM performance_schema.threads WHERE PROCESSLIST_ID = CONNECTION_ID())) c \
         WHERE {}t.PROCESSLIST_ID <> {}",
        table, which, own
    )
}

/// The events of a history read not seen before (`seen`: thread → last event id).
pub(super) fn history(rs: &ResultSet, own: &str, seen: &mut HashMap<String, u64>) -> Vec<ActivityEvent> {
    let mut out = vec![];
    for i in 0..rs.rows.len() {
        let (thread, id) = (cell(rs, i, 0), cell(rs, i, 1).parse::<u64>().unwrap_or(0));
        let last = seen.entry(thread.to_string()).or_insert(0);
        if id <= *last || cell(rs, i, 2) == own {
            continue;
        }
        *last = id;
        out.push(history_row(rs, i));
    }
    out
}

fn history_row(rs: &ResultSet, i: usize) -> ActivityEvent {
    let (sql, errno, message) = (cell(rs, i, 8), cell(rs, i, 9).parse::<u32>().unwrap_or(0), cell(rs, i, 10));
    // A statement inside no other one is the session's own query.
    let (kind, text) = match (errno, cell(rs, i, 11), cell(rs, i, 5)) {
        (1.., _, _) => (EventKind::Error, format!("{}\n{}", message, sql)),
        (0, "", _) => (EventKind::Query, sql.to_string()),
        (0, _, "TRIGGER") => (EventKind::Trigger, sql.to_string()),
        (0, _, _) => (EventKind::Function, sql.to_string()),
    };
    ActivityEvent {
        at: millis(cell(rs, i, 12)),
        kind,
        session: cell(rs, i, 2).to_string(),
        user: cell(rs, i, 3).to_string(),
        database: cell(rs, i, 4).to_string(),
        object: cell(rs, i, 6).to_string(),
        duration_ms: cell(rs, i, 7).parse().ok(),
        text,
    }
}
