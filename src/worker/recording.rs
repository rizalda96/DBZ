//! The Server Monitor's recording, on the monitor's own worker: runs what the server's
//! [`Recorder`] asks for and keeps it between reads.

use std::collections::HashMap;

use super::protocol::Started;
use crate::db::{DbError, Driver};
use crate::domain::{ActivityEvent, EventKind, ResultSet};
use crate::recording::{tag_views, Recorder, Taken};

/// A recording in progress.
pub(super) struct Active {
    recorder: Box<dyn Recorder>,
    /// Database → its views, loaded the first time a query there is read.
    views: HashMap<String, Vec<String>>,
}

/// Probes, plans and turns recording on. A step the server refuses puts back what
/// already ran, and the error names the rights recording needs.
pub(super) fn start(d: &mut dyn Driver, active: &mut Option<Active>, mut recorder: Box<dyn Recorder>) -> Result<Started, DbError> {
    let probe: Vec<Result<ResultSet, String>> = recorder.probe().iter().map(|sql| d.first_set("", sql).map_err(|e| e.to_string())).collect();
    let plan = recorder.plan(&probe).map_err(DbError::Invalid)?;
    if let Some(e) = plan.run.iter().find_map(|sql| d.query("", sql).err()) {
        undo(d, &plan.restore);
        return Err(DbError::Query(format!("{}\n{}", e, recorder.rights())));
    }
    *active = Some(Active { recorder, views: HashMap::new() });
    Ok(Started { restore: plan.restore, warnings: plan.warnings })
}

/// Best effort: a step put back here may never have run, and the start error is what
/// the user needs to see.
fn undo(d: &mut dyn Driver, steps: &[String]) {
    for sql in steps {
        let _ = d.query("", sql);
    }
}

/// What the server logged since the last read, with the views its queries used.
pub(super) fn read(d: &mut dyn Driver, active: &mut Option<Active>) -> Result<Taken, DbError> {
    let a = active.as_mut().ok_or_else(|| DbError::Invalid("Not recording".into()))?;
    let mut sets = vec![];
    for sql in a.recorder.read() {
        sets.push(d.first_set("", &sql)?);
    }
    let mut taken = a.recorder.take(&sets);
    load_views(d, &mut a.views, &taken.events);
    taken.events = tag_views(std::mem::take(&mut taken.events), &a.views);
    Ok(taken)
}

/// The views of each database a query ran in, once per database. A database whose
/// list can't be read gets none: its queries simply have no View events.
fn load_views(d: &mut dyn Driver, views: &mut HashMap<String, Vec<String>>, events: &[ActivityEvent]) {
    for e in events.iter().filter(|e| e.kind == EventKind::Query && !e.database.is_empty()) {
        if views.contains_key(&e.database) {
            continue;
        }
        let names = d.tables(&e.database).map(|t| t.into_iter().filter(|t| t.is_view).map(|t| t.name).collect()).unwrap_or_default();
        views.insert(e.database.clone(), names);
    }
}

/// Runs every step `Start` left (also after a crash, from the app's saved copy) and
/// returns the ones that failed with their errors.
pub(super) fn stop(d: &mut dyn Driver, active: &mut Option<Active>, steps: &[String]) -> Vec<(String, String)> {
    *active = None;
    steps.iter().filter_map(|sql| d.query("", sql).err().map(|e| (sql.clone(), e.to_string()))).collect()
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
