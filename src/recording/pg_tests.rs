//! PostgreSQL recording: csvlog records, their events, and what Start changes.

use base64::Engine;

use super::pg_csv::{events, records};
use super::postgres::PgRecorder;
use super::Recorder;
use crate::domain::{EventKind, ResultSet};

const AT: &str = "2026-12-18 10:01:02.114 WIB";

/// A csvlog line with `fields` (column index, value) set and the rest empty.
fn line(fields: &[(usize, &str)]) -> String {
    let mut cols = vec![String::new(); 23];
    cols[0] = AT.into();
    cols[1] = "app".into();
    cols[2] = "sales".into();
    cols[3] = "4812".into();
    for (i, v) in fields {
        cols[*i] = (*v).into();
    }
    let quoted: Vec<String> = cols.iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect();
    format!("{}\n", quoted.join(","))
}

fn message(text: &str) -> Vec<String> {
    let mut buf = line(&[(13, text)]).into_bytes();
    records(&mut buf).remove(0)
}

fn set(rows: &[&[Option<&str>]]) -> ResultSet {
    ResultSet { rows: rows.iter().map(|r| r.iter().map(|c| c.map(str::to_string)).collect()).collect(), has_rows: true, ..Default::default() }
}

#[test]
fn a_record_cut_in_the_middle_waits_for_the_rest() {
    let two = format!("{}{}", line(&[(13, "one")]), line(&[(13, "two")]));
    let cut = two.len() - 10;
    let mut buf = two.as_bytes()[..cut].to_vec();
    assert_eq!(records(&mut buf).len(), 1);
    buf.extend_from_slice(&two.as_bytes()[cut..]);
    let rest = records(&mut buf);
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0][13], "two");
    assert!(buf.is_empty());
}

#[test]
fn a_cut_inside_a_multibyte_character_is_kept_whole() {
    let text = line(&[(13, "duration: 1 ms  statement: select 'café'")]);
    let cut = text.find('é').map(|i| i + 1).unwrap_or(0);
    let mut buf = text.as_bytes()[..cut].to_vec();
    assert!(records(&mut buf).is_empty());
    buf.extend_from_slice(&text.as_bytes()[cut..]);
    assert_eq!(records(&mut buf)[0][13], "duration: 1 ms  statement: select 'café'");
}

#[test]
fn quoted_newlines_and_quotes_stay_in_the_field() {
    let r = message("statement: select \"a\"\nfrom t");
    assert_eq!(r[13], "statement: select \"a\"\nfrom t");
}

#[test]
fn a_statement_with_its_duration_is_a_query() {
    let e = events(&message("duration: 1.250 ms  statement: select 1"), "1");
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].kind, e[0].duration_ms, e[0].text.as_str()), (EventKind::Query, Some(1.25), "select 1"));
    assert_eq!((e[0].at.as_str(), e[0].session.as_str(), e[0].database.as_str()), ("2026-12-18 10:01:02.114", "4812", "sales"));
    let x = events(&message("duration: 0.5 ms  execute <unnamed>: select $1"), "1");
    assert_eq!((x[0].kind, x[0].text.as_str()), (EventKind::Query, "select $1"));
}

#[test]
fn parse_and_bind_lines_are_dropped() {
    assert!(events(&message("duration: 0.1 ms  parse <unnamed>: select 1"), "1").is_empty());
    assert!(events(&message("duration: 0.1 ms  bind <unnamed>: select 1"), "1").is_empty());
}

#[test]
fn triggers_come_out_of_the_top_level_plan() {
    let plan = "duration: 2.0 ms  plan:\nQuery Text: update orders set paid = true\nUpdate on orders  (actual rows=0 loops=1)\nTrigger trg_audit on orders: calls=1";
    let e = events(&message(plan), "1");
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].kind, e[0].object.as_str(), e[0].text.as_str(), e[0].duration_ms), (EventKind::Trigger, "trg_audit", "calls=1 on orders", None));
}

#[test]
fn a_nested_plan_is_a_function_event() {
    let mut buf = line(&[(13, "duration: 0.3 ms  plan:\nQuery Text: INSERT INTO audit VALUES (1)\nInsert on audit"), (18, "SQL statement \"INSERT INTO audit VALUES (1)\"\nPL/pgSQL function log_change() line 3 at SQL statement")]).into_bytes();
    let e = events(&records(&mut buf)[0], "1");
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].kind, e[0].object.as_str(), e[0].text.as_str(), e[0].duration_ms), (EventKind::Function, "log_change", "INSERT INTO audit VALUES (1)", Some(0.3)));
    let mut sql_fn = line(&[(13, "duration: 0.1 ms  plan:\nQuery Text: SELECT 1"), (18, "SQL function \"total\" statement 1")]).into_bytes();
    assert_eq!(events(&records(&mut sql_fn)[0], "1")[0].object, "total");
}

#[test]
fn connections_and_errors() {
    assert_eq!(events(&message("connection authorized: user=app database=sales"), "1")[0].kind, EventKind::Connect);
    assert_eq!(events(&message("disconnection: session time: 0:00:01.000"), "1")[0].kind, EventKind::Connect);
    assert_eq!(events(&message("checkpoint starting: time"), "1")[0].kind, EventKind::Server);
    let mut buf = line(&[(11, "ERROR"), (13, "relation \"x\" does not exist"), (19, "select * from x")]).into_bytes();
    let e = events(&records(&mut buf)[0], "1");
    assert_eq!((e[0].kind, e[0].text.as_str()), (EventKind::Error, "relation \"x\" does not exist\nselect * from x"));
}

#[test]
fn the_monitors_own_session_is_dropped() {
    assert!(events(&message("duration: 1 ms  statement: select 1"), "4812").is_empty());
}

fn probe(superuser: &str, collector: &str, dest: &str, auto_conf: &[&[Option<&str>]], explain: bool) -> Vec<Result<ResultSet, String>> {
    vec![
        Ok(set(&[&[Some(superuser)]])),
        Ok(set(&[&[Some(collector), Some(dest), Some(""), Some("99")]])),
        Ok(set(&[&[Some("log/postgresql.csv"), Some("1000")]])),
        Ok(set(auto_conf)),
        if explain { Ok(ResultSet::default()) } else { Err("could not access file \"auto_explain\"".into()) },
    ]
}

#[test]
fn plan_refuses_without_superuser_or_collector() {
    let mut r = PgRecorder::default();
    assert!(r.plan(&probe("f", "on", "stderr", &[], true)).unwrap_err().contains("superuser"));
    assert!(r.plan(&probe("t", "off", "stderr", &[], true)).unwrap_err().contains("logging_collector"));
}

#[test]
fn plan_turns_on_and_restores_only_what_it_changed() {
    let mut r = PgRecorder::default();
    let p = r.plan(&probe("t", "on", "stderr,csvlog", &[&[Some("log_connections"), Some("off")]], false)).unwrap();
    assert!(!p.run.iter().any(|s| s.contains("log_destination")));
    assert!(p.run.contains(&"ALTER SYSTEM SET log_min_duration_statement = '0'".to_string()));
    assert_eq!(p.run.last().map(String::as_str), Some("SELECT pg_reload_conf()"));
    assert!(p.restore.contains(&"ALTER SYSTEM SET log_connections = 'off'".to_string()));
    assert!(p.restore.contains(&"ALTER SYSTEM RESET log_min_duration_statement".to_string()));
    assert!(!p.restore.iter().any(|s| s.contains("log_destination")));
    assert_eq!(r.read(), vec!["SELECT pg_current_logfile('csvlog'), encode(pg_read_binary_file('log/postgresql.csv', 1000, 1048576), 'base64')".to_string()]);
}

#[test]
fn without_auto_explain_it_warns_and_leaves_preload_alone() {
    let mut r = PgRecorder::default();
    let p = r.plan(&probe("t", "on", "stderr", &[], false)).unwrap();
    assert!(p.run.contains(&"ALTER SYSTEM SET log_destination = 'stderr,csvlog'".to_string()));
    assert!(!p.run.iter().any(|s| s.contains("auto_explain") || s.contains("session_preload_libraries")));
    assert!(p.warnings[0].contains("not installed"));
    let with = PgRecorder::default().plan(&probe("t", "on", "stderr", &[], true)).unwrap();
    assert!(with.run.contains(&"ALTER SYSTEM SET session_preload_libraries = 'auto_explain'".to_string()));
    assert_eq!(with.restore[0], "LOAD 'auto_explain'");
}

#[test]
fn preload_libraries_are_set_one_literal_per_item() {
    let mut answers = probe("t", "on", "csvlog", &[&[Some("session_preload_libraries"), Some("pg_stat_statements, \"pg_hint_plan\"")]], true);
    answers[1] = Ok(set(&[&[Some("on"), Some("csvlog"), Some("pg_stat_statements,pg_hint_plan"), Some("99")]]));
    let p = PgRecorder::default().plan(&answers).unwrap();
    assert!(p.run.contains(&"ALTER SYSTEM SET session_preload_libraries = 'pg_stat_statements', 'pg_hint_plan', 'auto_explain'".to_string()));
    assert!(p.restore.contains(&"ALTER SYSTEM SET session_preload_libraries = 'pg_stat_statements', 'pg_hint_plan'".to_string()));
}

#[test]
fn a_new_log_file_is_followed_once_the_old_is_read() {
    let mut r = PgRecorder::default();
    r.plan(&probe("t", "on", "csvlog", &[], false)).unwrap();
    let chunk = base64::engine::general_purpose::STANDARD.encode(line(&[(13, "duration: 1 ms  statement: select 1")]));
    let got = r.take(&[set(&[&[Some("log/postgresql.csv"), Some(chunk.as_str())]])]);
    assert_eq!(got.events.len(), 1);
    assert!(r.read()[0].contains(&format!("'log/postgresql.csv', {}", 1000 + line(&[(13, "duration: 1 ms  statement: select 1")]).len())));
    r.take(&[set(&[&[Some("log/postgresql-2.csv"), Some("")]])]);
    assert!(r.read()[0].contains("'log/postgresql-2.csv', 0,"));
}
