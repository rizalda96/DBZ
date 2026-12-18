//! PostgreSQL's csvlog: complete records out of the bytes read so far, and the events
//! each record stands for.

use super::millis;
use crate::domain::{ActivityEvent, EventKind};

// Columns of a csvlog record, the same since PostgreSQL 10.
const LOG_TIME: usize = 0;
const USER: usize = 1;
const DATABASE: usize = 2;
const PID: usize = 3;
const SEVERITY: usize = 11;
const MESSAGE: usize = 13;
const CONTEXT: usize = 18;
const QUERY: usize = 19;

/// Takes the complete records out of `buf`. An unfinished one, also one cut inside a
/// character, stays in `buf` for the next read.
pub(super) fn records(buf: &mut Vec<u8>) -> Vec<Vec<String>> {
    let mut out = vec![];
    let mut start = 0;
    while let Some((fields, len)) = record(&buf[start..]) {
        out.push(fields);
        start += len;
    }
    buf.drain(..start);
    out
}

/// The record at the start of `bytes` and its length with its line end; None until its
/// line end has arrived.
fn record(bytes: &[u8]) -> Option<(Vec<String>, usize)> {
    let (mut fields, mut field, mut quoted, mut i) = (vec![], vec![], false, 0);
    while i < bytes.len() {
        match (quoted, bytes[i]) {
            (true, b'"') if bytes.get(i + 1) == Some(&b'"') => {
                field.push(b'"');
                i += 1;
            }
            (true, b'"') => quoted = false,
            (true, b) => field.push(b),
            (false, b'"') => quoted = true,
            (false, b',') => fields.push(text(&mut field)),
            (false, b'\n') => {
                fields.push(text(&mut field));
                return Some((fields, i + 1));
            }
            (false, b'\r') => {}
            (false, b) => field.push(b),
        }
        i += 1;
    }
    None
}

/// A whole field always ends on a character boundary, so nothing is lost here.
fn text(field: &mut Vec<u8>) -> String {
    String::from_utf8_lossy(&std::mem::take(field)).into_owned()
}

/// The events of one record; none for the monitor's own session.
pub(super) fn events(record: &[String], own_pid: &str) -> Vec<ActivityEvent> {
    let field = |i: usize| record.get(i).map(String::as_str).unwrap_or("");
    if field(PID) == own_pid {
        return vec![];
    }
    let base = ActivityEvent { at: millis(field(LOG_TIME)), session: field(PID).into(), user: field(USER).into(), database: field(DATABASE).into(), ..Default::default() };
    let (message, query) = (field(MESSAGE), field(QUERY));
    if matches!(field(SEVERITY), "ERROR" | "FATAL" | "PANIC") {
        let text = if query.is_empty() { message.to_string() } else { format!("{}\n{}", message, query) };
        return vec![ActivityEvent { kind: EventKind::Error, text, ..base }];
    }
    if let Some(rest) = message.strip_prefix("duration: ") {
        return timed(base, rest, field(CONTEXT));
    }
    let kind = if message.starts_with("connection ") || message.starts_with("disconnection:") { EventKind::Connect } else { EventKind::Server };
    vec![ActivityEvent { kind, text: message.to_string(), ..base }]
}

/// `X ms  statement: …`, `X ms  execute …: …`, `X ms  plan: …` (auto_explain).
fn timed(base: ActivityEvent, rest: &str, context: &str) -> Vec<ActivityEvent> {
    let Some((ms, what)) = rest.split_once(" ms  ") else {
        return vec![ActivityEvent { kind: EventKind::Server, text: format!("duration: {}", rest), ..base }];
    };
    let base = ActivityEvent { duration_ms: ms.trim().parse().ok(), ..base };
    if let Some(plan) = what.strip_prefix("plan:") {
        return plan_events(base, plan, context);
    }
    if what.starts_with("parse ") || what.starts_with("bind ") {
        return vec![];
    }
    let sql = what.strip_prefix("statement: ").or_else(|| what.strip_prefix("execute ").and_then(|s| s.split_once(": ")).map(|(_, sql)| sql));
    let (kind, text) = match sql {
        Some(sql) => (EventKind::Query, sql.to_string()),
        None => (EventKind::Server, format!("duration: {}", rest)),
    };
    vec![ActivityEvent { kind, text, ..base }]
}

/// The triggers a plan ran (`Trigger name on table: calls=N`), then, for a statement
/// inside a function, that statement. A top-level plan adds nothing else: its
/// statement is already logged as a query.
fn plan_events(base: ActivityEvent, plan: &str, context: &str) -> Vec<ActivityEvent> {
    let mut out: Vec<ActivityEvent> = plan.lines().filter_map(|l| trigger(&base, l.trim())).collect();
    let Some(function) = function_of(context) else { return out };
    let text = plan.lines().find_map(|l| l.trim().strip_prefix("Query Text: ")).unwrap_or("").to_string();
    out.push(ActivityEvent { kind: EventKind::Function, object: function, text, ..base });
    out
}

fn trigger(base: &ActivityEvent, line: &str) -> Option<ActivityEvent> {
    let (name, stats) = line.strip_prefix("Trigger ")?.split_once(": ")?;
    let (name, table) = name.split_once(" on ").unwrap_or((name, ""));
    let text = if table.is_empty() { stats.to_string() } else { format!("{} on {}", stats, table) };
    Some(ActivityEvent { kind: EventKind::Trigger, object: name.to_string(), text, duration_ms: None, ..base.clone() })
}

/// The function a nested statement ran in. The context starts with the statement
/// itself (`SQL statement "…"`); the function is on a later line:
/// `PL/pgSQL function log_change() line 3 at SQL statement` or `SQL function "f" statement 1`.
fn function_of(context: &str) -> Option<String> {
    context.lines().find_map(|line| {
        let after = line.strip_prefix("PL/pgSQL function ").or_else(|| line.strip_prefix("SQL function "))?;
        let name = after.trim_start_matches('"').split(['(', '"']).next()?.trim();
        (!name.is_empty()).then(|| name.to_string())
    })
}
