//! Live on MySQL / MariaDB: the last statements of every session from
//! `performance_schema.events_statements_history` (on by default since MySQL 5.7),
//! statements inside triggers and procedures included. Changes nothing on the server.
//! Without it, the sessions' running statements are sampled instead.

use std::collections::HashMap;

use super::live::{SampleRecorder, MYSQL_SAMPLE};
use super::mysql_rows::{history, history_sql};
use super::{cell, Recorder, StartPlan, Taken};
use crate::domain::ResultSet;

const SAMPLE_NOTE: &str = "performance_schema's statement history is off: Live sees only statements still running when it looks, once a second.";

pub(super) struct MySqlLive {
    own_thread: String,
    /// The history is readable; otherwise `sample` is read.
    history: bool,
    seen: HashMap<String, u64>,
    sample: SampleRecorder,
}

impl Default for MySqlLive {
    fn default() -> Self {
        MySqlLive { own_thread: String::new(), history: false, seen: HashMap::new(), sample: SampleRecorder::new(MYSQL_SAMPLE, SAMPLE_NOTE) }
    }
}

impl Recorder for MySqlLive {
    fn probe(&self) -> Vec<String> {
        vec![
            "SELECT @@performance_schema, CONNECTION_ID()".into(),
            "SELECT ENABLED FROM performance_schema.setup_consumers WHERE NAME = 'events_statements_history'".into(),
        ]
    }

    fn plan(&mut self, probe: &[Result<ResultSet, String>]) -> Result<StartPlan, String> {
        let answer = |i: usize| probe.get(i).and_then(|r| r.as_ref().ok());
        let vars = answer(0).ok_or("Could not read the server's settings.")?;
        self.own_thread = cell(vars, 0, 1).to_string();
        self.history = cell(vars, 0, 0) == "1" && answer(1).is_some_and(|rs| cell(rs, 0, 0).eq_ignore_ascii_case("YES"));
        if self.history {
            Ok(StartPlan::default())
        } else {
            self.sample.plan(&[])
        }
    }

    fn read(&self) -> Vec<String> {
        if self.history {
            vec![history_sql(&self.own_thread, "events_statements_history", false)]
        } else {
            self.sample.read()
        }
    }

    fn take(&mut self, sets: &[ResultSet]) -> Taken {
        if !self.history {
            return self.sample.take(sets);
        }
        let empty = ResultSet::default();
        let mut events = history(sets.first().unwrap_or(&empty), &self.own_thread, &mut self.seen);
        events.sort_by(|a, b| a.at.cmp(&b.at));
        Taken { events, warnings: vec![] }
    }

    fn rights(&self) -> &'static str {
        "Live needs only the right to read the server's session list."
    }
}
