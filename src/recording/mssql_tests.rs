//! SQL Server recording: the event session Start creates, and its events.

use super::mssql::MssqlRecorder;
use super::Recorder;
use crate::domain::{EventKind, ResultSet};

fn set(rows: &[Vec<Option<&str>>]) -> ResultSet {
    ResultSet { rows: rows.iter().map(|r| r.iter().map(|c| c.map(str::to_string)).collect()).collect(), has_rows: true, ..Default::default() }
}

fn started() -> MssqlRecorder {
    let mut r = MssqlRecorder::default();
    r.plan(&[Ok(set(&[vec![Some("57"), Some("1"), Some("1")]]))]).unwrap();
    r
}

fn row<'a>(seq: &'a str, name: &'a str, object_type: Option<&'a str>, text: Option<&'a str>) -> Vec<Option<&'a str>> {
    vec![Some(seq), Some("2026-12-18 10:01:02.1140000"), Some(name), Some("61"), Some("app"), Some("sales"), Some("trg_audit"), object_type, Some("1500"), text]
}

#[test]
fn plan_needs_both_permissions() {
    let mut r = MssqlRecorder::default();
    let err = r.plan(&[Ok(set(&[vec![Some("57"), Some("1"), Some("0")]]))]).unwrap_err();
    assert!(err.contains("VIEW SERVER STATE"));
}

#[test]
fn start_drops_a_leftover_session_first() {
    let mut r = MssqlRecorder::default();
    let p = r.plan(&[Ok(set(&[vec![Some("57"), Some("1"), Some("1")]]))]).unwrap();
    assert_eq!(p.run[0], p.restore[0]);
    assert!(p.run[0].contains("DROP EVENT SESSION [dbz_monitor]"));
    assert!(p.run[2].ends_with("STATE = START"));
}

#[test]
fn own_session_is_left_out_by_the_server() {
    let mut r = MssqlRecorder::default();
    let p = r.plan(&[Ok(set(&[vec![Some("57"), Some("1"), Some("1")]]))]).unwrap();
    assert!(p.run[1].contains("[sqlserver].[session_id] <> 57"));
    assert!(p.run[1].contains("ADD EVENT sqlserver.sp_statement_completed("));
    assert!(p.run[1].contains("[severity] >= 11"));
}

#[test]
fn events_by_name() {
    let mut r = started();
    let rs = set(&[
        row("1", "sql_batch_completed", None, Some("update orders set paid = 1")),
        row("2", "module_end", Some("TRIGGER"), None),
        row("3", "sp_statement_completed", Some("PROC"), Some("insert into audit values (1)")),
        row("4", "error_reported", None, Some("Invalid object name 'x'.")),
        row("5", "login", None, None),
    ]);
    let got = r.take(&[rs]);
    let kinds: Vec<EventKind> = got.events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![EventKind::Query, EventKind::Trigger, EventKind::Function, EventKind::Error, EventKind::Connect]);
    assert_eq!((got.events[0].at.as_str(), got.events[0].duration_ms, got.events[0].session.as_str()), ("2026-12-18 10:01:02.114", Some(1.5), "61"));
    assert_eq!(got.events[4].text, "login");
    assert!(got.warnings.is_empty());
}

#[test]
fn a_gap_in_the_sequence_warns() {
    let mut r = started();
    r.take(&[set(&[row("3", "login", None, None)])]);
    let got = r.take(&[set(&[row("10", "login", None, None)])]);
    assert_eq!(got.warnings, vec!["6 events were lost: the server is too busy for the ring buffer.".to_string()]);
}

#[test]
fn reads_go_on_from_the_last_sequence() {
    let mut r = started();
    assert!(r.read()[0].contains("> 0 ORDER BY 1"));
    r.take(&[set(&[row("41", "login", None, None)])]);
    assert!(r.read()[0].contains("> 41 ORDER BY 1"));
}
