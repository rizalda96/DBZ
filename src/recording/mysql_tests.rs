//! MySQL recording: what Start changes, how reads go, and rows into events.

use super::mysql::MySqlRecorder;
use super::Recorder;
use crate::domain::{EventKind, ResultSet};

fn set(rows: &[&[Option<&str>]]) -> ResultSet {
    ResultSet { rows: rows.iter().map(|r| r.iter().map(|c| c.map(str::to_string)).collect()).collect(), has_rows: true, ..Default::default() }
}

/// general_log on/off, log_output, performance_schema on/off; history consumer "NO".
fn started(general_log: &str, output: &str, pfs: &str) -> (MySqlRecorder, super::StartPlan) {
    let mut r = MySqlRecorder::default();
    let probe = vec![
        Ok(set(&[&[Some(general_log), Some(output), Some(pfs), Some("77"), Some("2026-12-18 10:00:00.000000")]])),
        if pfs == "1" { Ok(set(&[&[Some("NO")]])) } else { Err("Table 'performance_schema.setup_consumers' doesn't exist".into()) },
        Ok(set(&[&[Some("12"), Some("500")]])),
        Ok(set(&[&[Some("31"), Some("crm")]])),
    ];
    let plan = r.plan(&probe).unwrap();
    (r, plan)
}

fn general_row<'a>(at: &'a str, thread: &'a str, command: &'a str, argument: &'a str) -> [Option<&'a str>; 5] {
    [Some(at), Some("app[app] @ localhost [127.0.0.1]"), Some(thread), Some(command), Some(argument)]
}

#[test]
fn plan_owns_the_log_only_when_it_was_off() {
    let (_, off) = started("0", "TABLE", "1");
    assert!(off.run.contains(&"SET GLOBAL general_log = 'ON'".to_string()));
    assert!(off.restore.contains(&"TRUNCATE TABLE mysql.general_log".to_string()));
    let (_, on) = started("1", "TABLE", "1");
    assert!(!on.run.iter().any(|s| s.contains("general_log = 'ON'")));
    assert!(!on.restore.iter().any(|s| s.contains("TRUNCATE")));
    assert!(on.warnings.iter().any(|w| w.contains("already on")));
}

#[test]
fn log_output_keeps_file() {
    let (_, p) = started("0", "FILE", "1");
    assert_eq!(p.run[1], "SET GLOBAL log_output = 'FILE,TABLE'");
    assert_eq!(p.run[2], "SET GLOBAL general_log = 'ON'");
    assert!(p.restore.contains(&"SET GLOBAL log_output = 'FILE'".to_string()));
    assert!(p.run.iter().any(|s| s.contains("SET ENABLED = 'YES'")));
}

#[test]
fn reading_rotates_the_table_it_owns() {
    let (r, _) = started("0", "TABLE", "1");
    let sql = r.read();
    assert_eq!(sql.len(), 5);
    assert_eq!(sql[0], "DROP TABLE IF EXISTS mysql.dbz_general_log_old");
    assert!(sql[2].starts_with("RENAME TABLE mysql.general_log TO mysql.dbz_general_log_old"));
    assert!(sql[3].contains("FROM mysql.dbz_general_log_old WHERE event_time > '2026-12-18 10:00:00.000000' AND thread_id <> 77"));
    assert!(sql[4].contains("t.PROCESSLIST_ID <> 77"));
}

#[test]
fn reading_a_shared_log_goes_by_time() {
    let (mut r, _) = started("1", "TABLE", "0");
    assert_eq!(r.read().len(), 1);
    assert!(r.read()[0].contains("event_time > '2026-12-18 10:00:00.000000'"));
    r.take(&[set(&[&general_row("2026-12-18 10:00:01.250031", "9", "Query", "select 1")])]);
    assert!(r.read()[0].contains("event_time > '2026-12-18 10:00:01.250031'"));
}

#[test]
fn general_log_rows_become_events_with_their_threads_database() {
    let (mut r, _) = started("0", "TABLE", "0");
    let log = set(&[
        &general_row("2026-12-18 10:00:01.000001", "9", "Connect", "app@localhost on sales using TCP/IP"),
        &general_row("2026-12-18 10:00:01.000002", "9", "Query", "update orders set paid = 1"),
        &general_row("2026-12-18 10:00:01.000003", "9", "Quit", ""),
    ]);
    let got = r.take(&[ResultSet::default(), ResultSet::default(), ResultSet::default(), log, ResultSet::default()]).events;
    assert_eq!(got.iter().map(|e| e.kind).collect::<Vec<_>>(), vec![EventKind::Connect, EventKind::Query, EventKind::Connect]);
    assert_eq!((got[1].database.as_str(), got[1].user.as_str(), got[1].session.as_str(), got[1].at.as_str()), ("sales", "app", "9", "2026-12-18 10:00:01.000"));
}

#[test]
fn the_monitors_own_thread_is_dropped() {
    let (mut r, _) = started("0", "TABLE", "0");
    let log = set(&[&general_row("2026-12-18 10:00:01.000001", "77", "Query", "select 1")]);
    assert!(r.take(&[ResultSet::default(), ResultSet::default(), ResultSet::default(), log]).events.is_empty());
}

#[test]
fn a_session_opened_before_start_has_its_database() {
    let (mut r, _) = started("1", "TABLE", "0");
    let log = set(&[&general_row("2026-12-18 10:00:01.000001", "31", "Query", "select * from leads")]);
    assert_eq!(r.take(&[log]).events[0].database, "crm");
}

fn history_row<'a>(thread: &'a str, id: &'a str, object_type: Option<&'a str>, errno: &'a str) -> [Option<&'a str>; 13] {
    [Some(thread), Some(id), Some("9"), Some("app"), Some("sales"), object_type, Some("trg_audit"), Some("0.2"), Some("INSERT INTO audit VALUES (1)"), Some(errno), Some("Duplicate entry"), Some("STATEMENT"), Some("2026-12-18 10:00:01.500000")]
}

#[test]
fn trigger_statements_from_performance_schema() {
    let (mut r, _) = started("0", "TABLE", "1");
    let history = set(&[&history_row("12", "501", Some("TRIGGER"), "0"), &history_row("12", "502", Some("TRIGGER"), "1062")]);
    let got = r.take(&[ResultSet::default(), ResultSet::default(), ResultSet::default(), ResultSet::default(), history]).events;
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].kind, got[0].object.as_str(), got[0].duration_ms), (EventKind::Trigger, "trg_audit", Some(0.2)));
    assert_eq!((got[1].kind, got[1].text.as_str()), (EventKind::Error, "Duplicate entry\nINSERT INTO audit VALUES (1)"));
}

#[test]
fn an_event_seen_before_is_not_repeated() {
    let (mut r, _) = started("0", "TABLE", "1");
    // Thread 12 was at event 500 when recording started.
    let history = set(&[&history_row("12", "500", Some("TRIGGER"), "0"), &history_row("12", "501", Some("PROCEDURE"), "0")]);
    let sets = [ResultSet::default(), ResultSet::default(), ResultSet::default(), ResultSet::default(), history];
    let got = r.take(&sets).events;
    assert_eq!((got.len(), got[0].kind), (1, EventKind::Function));
    assert!(r.take(&sets).events.is_empty());
}

#[test]
fn without_performance_schema_it_warns() {
    let (r, p) = started("0", "TABLE", "0");
    assert!(p.warnings.iter().any(|w| w.contains("performance_schema is off")));
    assert!(!r.read().iter().any(|s| s.contains("performance_schema")));
}
