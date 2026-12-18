//! Live: nothing changes on the server, and each statement shows once.

use super::{recorder_for, Mode, Recorder};
use crate::domain::{DbKind, EventKind, ResultSet};

fn set(rows: &[&[Option<&str>]]) -> ResultSet {
    ResultSet { rows: rows.iter().map(|r| r.iter().map(|c| c.map(str::to_string)).collect()).collect(), has_rows: true, ..Default::default() }
}

/// A sample row: session, start key, statement; finished ones have a duration.
fn sample<'a>(session: &'a str, key: &'a str, duration: Option<&'a str>, sql: &'a str) -> [Option<&'a str>; 7] {
    [Some(session), Some("app"), Some("sales"), Some(key), Some("2026-12-18 10:00:01.250"), duration, Some(sql)]
}

#[test]
fn live_changes_nothing_on_any_server() {
    for kind in [DbKind::PostgreSql, DbKind::MySql, DbKind::SqlServer] {
        let mut r = recorder_for(kind, Mode::Live);
        let probe: Vec<Result<ResultSet, String>> = r.probe().iter().map(|_| Ok(set(&[&[Some("1"), Some("77")]]))).collect();
        let plan = r.plan(&probe).unwrap();
        assert!(plan.run.is_empty() && plan.restore.is_empty(), "{kind:?}");
        assert_eq!(r.read().len(), 1, "{kind:?}");
    }
}

#[test]
fn each_statement_is_a_new_row_once() {
    let mut r = recorder_for(DbKind::PostgreSql, Mode::Live);
    r.plan(&[]).unwrap();
    let running = set(&[&sample("41", "10:00:01.250031", None, "select * from orders")]);
    let first = r.take(std::slice::from_ref(&running)).events;
    assert_eq!((first.len(), first[0].kind, first[0].session.as_str(), first[0].at.as_str()), (1, EventKind::Query, "41", "2026-12-18 10:00:01.250"));
    let done = set(&[&sample("41", "10:00:01.250031", Some("12.5"), "select * from orders")]);
    assert!(r.take(&[done]).events.is_empty(), "the same run, now finished, is not repeated");
    let again = set(&[&sample("41", "10:00:03.000001", Some("3"), "select * from orders")]);
    let second = r.take(&[again]).events;
    assert_eq!((second.len(), second[0].duration_ms), (1, Some(3.0)), "run again: a new row");
}

#[test]
fn a_session_that_left_and_came_back_shows_again() {
    let mut r = recorder_for(DbKind::SqlServer, Mode::Live);
    let row = set(&[&sample("52", "2026-12-18 10:00:01.250", None, "select 1")]);
    assert_eq!(r.take(std::slice::from_ref(&row)).events.len(), 1);
    assert!(r.take(&[set(&[])]).events.is_empty());
    assert_eq!(r.take(&[row]).events.len(), 1);
}

#[test]
fn mysql_reads_the_statement_history_when_it_is_on() {
    let mut r = recorder_for(DbKind::MySql, Mode::Live);
    r.plan(&[Ok(set(&[&[Some("1"), Some("77")]])), Ok(set(&[&[Some("YES")]]))]).unwrap();
    let sql = r.read();
    assert!(sql[0].contains("performance_schema.events_statements_history h") && sql[0].contains("t.PROCESSLIST_ID <> 77"), "{}", sql[0]);
    let top = [Some("12"), Some("501"), Some("9"), Some("app"), Some("sales"), None, None, Some("1.5"), Some("update orders set paid = 1"), Some("0"), None, None, Some("2026-12-18 10:00:01.500000")];
    let got = r.take(&[set(&[&top])]).events;
    assert_eq!((got[0].kind, got[0].session.as_str()), (EventKind::Query, "9"));
    assert!(r.take(&[set(&[&top])]).events.is_empty());
}

#[test]
fn mysql_without_history_samples_running_statements() {
    let mut r = recorder_for(DbKind::MySql, Mode::Live);
    let plan = r.plan(&[Ok(set(&[&[Some("0"), Some("77")]])), Err("off".into())]).unwrap();
    assert!(plan.warnings[0].contains("still running"));
    assert!(r.read()[0].contains("information_schema.PROCESSLIST"));
}
