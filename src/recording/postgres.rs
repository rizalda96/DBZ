//! PostgreSQL: statements, connections and errors from the server's csvlog, and with
//! auto_explain the triggers and the statements inside functions. Start changes settings
//! with ALTER SYSTEM and a reload; nothing here needs a restart.

use std::collections::HashMap;

use base64::Engine;

use super::{cell, pg_csv, Recorder, StartPlan, Taken};
use crate::domain::{DbKind, ResultSet};
use crate::sql::dialect_for;

/// Bytes read from the log at a time.
const CHUNK: u64 = 1_048_576;
const AUTO_EXPLAIN: [(&str, &str); 5] = [
    ("auto_explain.log_min_duration", "0"),
    ("auto_explain.log_nested_statements", "on"),
    ("auto_explain.log_analyze", "on"),
    ("auto_explain.log_triggers", "on"),
    // Timing every plan node costs the server most; triggers then show calls only.
    ("auto_explain.log_timing", "off"),
];
const SETTINGS: [&str; 10] = [
    "log_destination",
    "log_min_duration_statement",
    "log_connections",
    "log_disconnections",
    "session_preload_libraries",
    "auto_explain.log_min_duration",
    "auto_explain.log_nested_statements",
    "auto_explain.log_analyze",
    "auto_explain.log_triggers",
    "auto_explain.log_timing",
];

#[derive(Default)]
pub(super) struct PgRecorder {
    own_pid: String,
    /// The csvlog file being read; empty until the server names one.
    file: String,
    offset: u64,
    /// Bytes of a record not complete yet.
    carry: Vec<u8>,
}

fn lit(s: &str) -> String {
    dialect_for(DbKind::PostgreSql).str_literal(s)
}

/// `list` (comma separated, as PostgreSQL shows it) has `item`.
fn has_item(list: &str, item: &str) -> bool {
    list.split(',').any(|s| s.trim().trim_matches('"').eq_ignore_ascii_case(item))
}

/// The value of `ALTER SYSTEM SET name = …`. PostgreSQL quotes each item of
/// `session_preload_libraries` as a whole, so `'a,b'` would be one library named `a,b`
/// and no new session could start: that list goes as one literal per item.
fn set_value(name: &str, value: &str) -> String {
    if name != "session_preload_libraries" {
        return lit(value);
    }
    let items: Vec<String> = value.split(',').map(|s| s.trim().trim_matches('"')).filter(|s| !s.is_empty()).map(lit).collect();
    if items.is_empty() {
        lit("")
    } else {
        items.join(", ")
    }
}

fn with_item(list: &str, item: &str) -> String {
    if list.trim().is_empty() {
        item.to_string()
    } else {
        format!("{},{}", list, item)
    }
}

impl PgRecorder {
    /// The settings Start changes, with their new values.
    fn wanted(&self, settings: &ResultSet, explain: bool) -> Vec<(&'static str, String)> {
        let (dest, preload) = (cell(settings, 0, 1), cell(settings, 0, 2));
        let mut wanted = vec![];
        if !has_item(dest, "csvlog") {
            wanted.push(("log_destination", with_item(dest, "csvlog")));
        }
        wanted.extend([("log_min_duration_statement", "0".to_string()), ("log_connections", "on".to_string()), ("log_disconnections", "on".to_string())]);
        if explain {
            if !has_item(preload, "auto_explain") {
                wanted.push(("session_preload_libraries", with_item(preload, "auto_explain")));
            }
            wanted.extend(AUTO_EXPLAIN.iter().map(|(n, v)| (*n, v.to_string())));
        }
        wanted
    }
}

/// Puts each setting back as `postgresql.auto.conf` had it: its old value, or none.
fn restore_steps(wanted: &[(&str, String)], auto_conf: &HashMap<String, String>, explain: bool) -> Vec<String> {
    // The auto_explain settings are only known to a session that loaded the module,
    // and Stop may run on a new one (after a crash).
    let mut steps: Vec<String> = if explain { vec!["LOAD 'auto_explain'".into()] } else { vec![] };
    steps.extend(wanted.iter().map(|(name, _)| match auto_conf.get(*name) {
        Some(old) => format!("ALTER SYSTEM SET {} = {}", name, set_value(name, old)),
        None => format!("ALTER SYSTEM RESET {}", name),
    }));
    steps.push("SELECT pg_reload_conf()".into());
    steps
}

impl Recorder for PgRecorder {
    fn probe(&self) -> Vec<String> {
        let names: Vec<String> = SETTINGS.iter().map(|n| lit(n)).collect();
        vec![
            "SELECT rolsuper FROM pg_roles WHERE rolname = current_user".into(),
            "SELECT current_setting('logging_collector'), current_setting('log_destination'), current_setting('session_preload_libraries'), pg_backend_pid()::text".into(),
            "SELECT f, (pg_stat_file(f)).size FROM pg_current_logfile('csvlog') f".into(),
            format!("SELECT name, setting FROM pg_file_settings WHERE sourcefile LIKE '%postgresql.auto.conf' AND name IN ({}) ORDER BY seqno", names.join(", ")),
            "LOAD 'auto_explain'".into(),
        ]
    }

    fn plan(&mut self, probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        let answer = |i: usize| probe.get(i).and_then(|r| r.as_ref().ok());
        if !answer(0).is_some_and(|rs| matches!(cell(rs, 0, 0), "t" | "true" | "1")) {
            return Err("Recording needs a superuser on PostgreSQL.".into());
        }
        let settings = answer(1).ok_or("Could not read the server's settings.")?;
        if cell(settings, 0, 0) != "on" {
            return Err("logging_collector is off. Run ALTER SYSTEM SET logging_collector = on, then restart the server.".into());
        }
        self.own_pid = cell(settings, 0, 3).to_string();
        if let Some(log) = answer(2) {
            self.file = cell(log, 0, 0).to_string();
            self.offset = cell(log, 0, 1).parse().unwrap_or(0);
        }
        let auto_conf: HashMap<String, String> = answer(3).map(|rs| rs.rows.iter().filter_map(|r| Some((r.first()?.clone()?, r.get(1)?.clone().unwrap_or_default()))).collect()).unwrap_or_default();
        let explain = probe.get(4).is_some_and(Result::is_ok);
        let wanted = self.wanted(settings, explain);
        let mut run: Vec<String> = wanted.iter().map(|(name, value)| format!("ALTER SYSTEM SET {} = {}", name, set_value(name, value))).collect();
        run.push("SELECT pg_reload_conf()".into());
        let warning = if explain {
            "Triggers and statements inside functions are recorded for connections opened after Start."
        } else {
            "auto_explain is not installed on the server: triggers and statements inside functions are not recorded."
        };
        Ok(StartPlan { run, restore: restore_steps(&wanted, &auto_conf, explain), warnings: vec![warning.into()] })
    }

    fn read(&self) -> Vec<String> {
        if self.file.is_empty() {
            return vec!["SELECT pg_current_logfile('csvlog'), NULL".into()];
        }
        vec![format!("SELECT pg_current_logfile('csvlog'), encode(pg_read_binary_file({}, {}, {}), 'base64')", lit(&self.file), self.offset, CHUNK)]
    }

    fn take(&mut self, sets: &[ResultSet]) -> Taken {
        let Some(rs) = sets.first() else { return Taken::default() };
        let (current, chunk) = (cell(rs, 0, 0), cell(rs, 0, 1));
        let clean: String = chunk.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = match base64::engine::general_purpose::STANDARD.decode(clean) {
            Ok(b) => b,
            Err(e) => return Taken { events: vec![], warnings: vec![format!("Could not read the server log: {}", e)] },
        };
        if bytes.is_empty() {
            // Nothing more in this file: once the server writes to another, go on there.
            if !current.is_empty() && current != self.file {
                (self.file, self.offset) = (current.to_string(), 0);
                self.carry.clear();
            }
            return Taken::default();
        }
        self.offset += bytes.len() as u64;
        self.carry.extend(bytes);
        let events = pg_csv::records(&mut self.carry).iter().flat_map(|r| pg_csv::events(r, &self.own_pid)).collect();
        Taken { events, warnings: vec![] }
    }

    fn rights(&self) -> &'static str {
        "Recording on PostgreSQL needs a superuser."
    }
}
