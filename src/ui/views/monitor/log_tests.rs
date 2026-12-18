//! The Log page's state: the kept events, what is shown, and the selection.

use super::{ActivityLog, RecState, MAX_EVENTS};
use crate::domain::{ActivityEvent, EventKind};

fn event(kind: EventKind, text: &str) -> ActivityEvent {
    ActivityEvent { user: "app".into(), ..ActivityEvent::new(kind, "2026-12-18 10:00:00.000", text) }
}

fn texts(log: &ActivityLog) -> Vec<String> {
    log.shown.rows.iter().map(|r| r[7].clone().unwrap_or_default()).collect()
}

#[test]
fn the_log_keeps_the_newest_ten_thousand() {
    let mut log = ActivityLog::new();
    log.push((0..MAX_EVENTS + 5).map(|i| event(EventKind::Query, &format!("select {}", i))).collect());
    assert_eq!((log.shown.rows.len(), log.dropped), (MAX_EVENTS, 5));
    assert_eq!(texts(&log).last().map(String::as_str), Some("select 5"));
}

#[test]
fn newest_first() {
    let mut log = ActivityLog::new();
    log.push(vec![event(EventKind::Query, "select 1")]);
    log.push(vec![event(EventKind::Query, "select\n  2")]);
    assert_eq!(texts(&log), ["select 2", "select 1"]);
    assert_eq!(log.shown.columns[0], "Time");
}

#[test]
fn kinds_can_be_hidden() {
    let mut log = ActivityLog::new();
    log.push(vec![event(EventKind::Query, "select 1"), event(EventKind::Connect, "connection authorized")]);
    log.show[EventKind::ALL.iter().position(|k| *k == EventKind::Connect).unwrap_or(0)] = false;
    log.apply_view();
    assert_eq!(texts(&log), ["select 1"]);
}

#[test]
fn search_looks_in_every_column() {
    let mut log = ActivityLog::new();
    log.push(vec![event(EventKind::Query, "select 1"), ActivityEvent { user: "etl".into(), ..event(EventKind::Query, "select 2") }]);
    log.search = "ETL".into();
    log.apply_view();
    assert_eq!(texts(&log), ["select 2"]);
    log.search = "trigger".into();
    log.apply_view();
    assert!(texts(&log).is_empty());
}

#[test]
fn the_selection_follows_the_shown_rows() {
    let mut log = ActivityLog::new();
    log.push(vec![event(EventKind::Query, "select 1"), event(EventKind::Error, "boom")]);
    log.grid_sel.cell = Some((1, 7));
    assert_eq!(log.selected().map(|e| e.text.as_str()), Some("select 1"));
    log.push(vec![event(EventKind::Query, "select 3")]);
    assert_eq!((log.grid_sel.cell, log.selected().map(|e| e.text.as_str())), (Some((2, 7)), Some("select 1")));
    log.search = "boom".into();
    log.apply_view();
    assert_eq!(log.selected(), None);
}

#[test]
fn the_selected_event_and_its_open_cell_follow_new_rows() {
    let mut log = ActivityLog::new();
    log.push(vec![event(EventKind::Query, "select 1"), event(EventKind::Query, "select 2")]);
    (log.grid_sel.cell, log.grid_sel.viewing) = (Some((0, 7)), Some((0, 7)));
    let id = log.selected_id();
    log.push(vec![event(EventKind::Query, "select 3")]);
    assert_eq!(log.selected_id(), id, "still the same event after new ones arrive");
    assert_eq!(log.grid_sel.viewing, Some((1, 7)), "the open cell follows its row");
}

#[test]
fn clear_empties_everything() {
    let mut log = ActivityLog::new();
    log.state = RecState::On { since: "10:00:00".into() };
    log.push(vec![event(EventKind::Query, "select 1")]);
    log.grid_sel.cell = Some((0, 0));
    log.clear();
    assert!(log.shown.rows.is_empty() && log.selected().is_none());
    assert_eq!(log.state, RecState::On { since: "10:00:00".into() }, "recording goes on");
    assert_eq!(log.status(), "Live since 10:00:00  ·  0 events");
    log.full = true;
    assert_eq!(log.status(), "Recording everything since 10:00:00  ·  0 events");
}
