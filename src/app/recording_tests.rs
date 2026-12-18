//! Which recordings are busy, orphaned or due a read.

use std::time::{Duration, Instant};

use super::{record_key, Live, Recordings};

fn live(tab: u64, started: bool) -> Live {
    Live { tab, cid: 1, restore: vec!["off".into()], full: true, started, last_read: None, reading: false, stopping: false, lost: false }
}

#[test]
fn live_is_kept_per_tab_and_full_per_server() {
    assert_eq!(record_key("PostgreSql|db1|5432", 7, true), "PostgreSql|db1|5432");
    assert_ne!(record_key("PostgreSql|db1|5432", 7, false), record_key("PostgreSql|db1|5432", 8, false));
    let mut r = Recordings::default();
    r.active.insert(record_key("PostgreSql|db1|5432", 7, false), live(7, true));
    assert_eq!(r.other_recorder("PostgreSql|db1|5432", 8), None, "Live on another tab does not block");
}

#[test]
fn a_server_recorded_by_another_tab_is_busy() {
    let mut r = Recordings::default();
    r.active.insert("PostgreSql|db1|5432".into(), live(7, true));
    assert_eq!(r.other_recorder("PostgreSql|db1|5432", 8), Some(1));
    assert_eq!(r.other_recorder("PostgreSql|db1|5432", 7), None);
    assert_eq!(r.other_recorder("PostgreSql|db2|5432", 8), None);
}

#[test]
fn a_closed_tab_leaves_an_orphan_once_started() {
    let mut r = Recordings::default();
    r.active.insert("a".into(), live(7, true));
    r.active.insert("b".into(), live(8, false));
    assert_eq!(r.orphans(&[]), vec!["a".to_string()], "a start still on its way is stopped when it arrives");
    assert!(r.orphans(&[7]).is_empty());
    assert!(r.holds_tab(8), "its worker must stay for the answer");
}

/// Changes the recording of tab 7.
fn set(r: &mut Recordings, change: impl FnOnce(&mut Live)) {
    if let Some(l) = r.live_mut(7) {
        change(l);
    }
}

#[test]
fn reads_wait_a_second_and_for_the_last_answer() {
    let mut r = Recordings::default();
    r.active.insert("a".into(), live(7, true));
    let now = Instant::now();
    assert_eq!(r.due(now), vec![7]);
    set(&mut r, |l| {
        (l.reading, l.last_read) = (true, Some(now));
    });
    assert!(r.due(now + Duration::from_secs(5)).is_empty(), "an answer is awaited");
    set(&mut r, |l| l.reading = false);
    assert!(r.due(now + Duration::from_millis(500)).is_empty());
    assert_eq!(r.due(now + Duration::from_secs(1)), vec![7]);
    set(&mut r, |l| l.lost = true);
    assert!(r.due(now + Duration::from_secs(9)).is_empty(), "a lost connection is not read");
}
