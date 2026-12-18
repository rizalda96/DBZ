//! Whether typed or pasted text is a value its column can hold, in the spelling the
//! server takes, and the time part of dates. No egui here.

use super::form_fields::{bool_text, is_true, Day, FieldKind};
use crate::domain::{Cell, DbKind};

impl FieldKind {
    /// `text` as a value of this kind: the cell to store, or None when it isn't one.
    /// Emptied, anything but text is NULL.
    pub fn read(&self, db: DbKind, text: &str) -> Option<Cell> {
        let t = text.trim();
        let checked = |ok: bool| ok.then(|| Some(t.to_string()));
        match self {
            FieldKind::Text | FieldKind::Long => Some(Some(text.to_string())),
            FieldKind::ReadOnly => None,
            FieldKind::Choice(values) if t.is_empty() && !values.iter().any(|v| v.is_empty()) => Some(None),
            FieldKind::Choice(values) => {
                let exact = values.iter().find(|v| *v == text);
                exact.or_else(|| values.iter().find(|v| v.eq_ignore_ascii_case(t))).cloned().map(Some)
            }
            _ if t.is_empty() => Some(None),
            FieldKind::Bool => read_bool(db, t).map(Some),
            FieldKind::Integer => checked(is_integer(t)),
            FieldKind::Decimal => checked(t.parse::<f64>().is_ok()),
            FieldKind::Date => checked((t.len() == 10 && Day::parse(t).is_some()) || is_endless(t)),
            FieldKind::DateTime => checked(is_date_time(t) || is_endless(t)),
            FieldKind::Time => checked(Clock::parse(t).is_some_and(|(_, rest)| is_time_end(rest))),
        }
    }

    /// The values to pick from, with how each is shown.
    pub fn options(&self, db: DbKind) -> Vec<(String, String)> {
        match self {
            FieldKind::Bool => [true, false].map(|on| (bool_text(db, on).to_string(), on.to_string())).to_vec(),
            FieldKind::Choice(values) => values.iter().map(|v| (v.clone(), v.clone())).collect(),
            _ => vec![],
        }
    }

    /// Has a calendar, a clock or both.
    pub fn is_temporal(&self) -> bool {
        matches!(self, FieldKind::Date | FieldKind::DateTime | FieldKind::Time)
    }
}

fn read_bool(db: DbKind, t: &str) -> Option<String> {
    let no = matches!(t.to_ascii_lowercase().as_str(), "f" | "false" | "0" | "n" | "no" | "off");
    if no || is_true(t) {
        return Some(bool_text(db, !no).to_string());
    }
    // MySQL's boolean is a TINYINT(1), and some tables keep other small numbers in it.
    let small_number = matches!(db, DbKind::MySql | DbKind::MariaDb) && t.parse::<i8>().is_ok();
    small_number.then(|| t.to_string())
}

fn is_integer(t: &str) -> bool {
    let digits = t.strip_prefix('-').unwrap_or(t);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// PostgreSQL's dates without an end.
fn is_endless(t: &str) -> bool {
    matches!(t, "infinity" | "-infinity")
}

/// `2025-06-21`, then optionally a time of day with a fraction and a zone.
fn is_date_time(t: &str) -> bool {
    if Day::parse(t).is_none() {
        return false;
    }
    let rest = &t[10..];
    let Some(time) = rest.strip_prefix([' ', 'T']) else { return rest.is_empty() };
    Clock::parse(time.trim_start()).is_some_and(|(clock, end)| clock.in_a_day() && is_time_end(end))
}

/// What may follow the seconds: `.123`, then `Z` or `+07:00`.
fn is_time_end(rest: &str) -> bool {
    let zone = rest.strip_prefix('.').map_or(rest, |f| f.trim_start_matches(|c: char| c.is_ascii_digit())).trim();
    if zone.is_empty() || zone.eq_ignore_ascii_case("z") {
        return true;
    }
    zone.strip_prefix(['+', '-']).is_some_and(|z| z.len() >= 2 && z.chars().all(|c| c.is_ascii_digit() || c == ':'))
}

/// A time of day. MySQL's TIME is also a duration, so the hour can be negative or past 23.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

impl Clock {
    /// The `HH:MM[:SS]` that `t` starts with, and what follows it.
    pub fn parse(t: &str) -> Option<(Clock, &str)> {
        let (hour, rest) = t.split_once(':')?;
        let (minute, rest) = two_digits(rest)?;
        let (second, rest) = match rest.strip_prefix(':') {
            Some(r) => two_digits(r)?,
            None => (0, rest),
        };
        let valid = is_integer(hour) && hour.len() <= 4 && minute < 60 && second < 60;
        valid.then_some((Clock { hour: hour.parse().ok()?, minute, second }, rest))
    }

    pub fn in_a_day(self) -> bool {
        (0..24).contains(&self.hour)
    }

    fn text(self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }

    /// The time in a value of `kind`; midnight when it has none yet.
    pub fn of(value: &str, kind: &FieldKind) -> Clock {
        Clock::parse(time_part(value, kind)).map_or_else(Clock::default, |(c, _)| c)
    }
}

fn two_digits(t: &str) -> Option<(i32, &str)> {
    let n = t.get(..2).filter(|n| n.bytes().all(|b| b.is_ascii_digit()))?;
    Some((n.parse().ok()?, &t[2..]))
}

/// The part of a value of `kind` that holds its time.
fn time_part<'a>(value: &'a str, kind: &FieldKind) -> &'a str {
    let v = value.trim();
    match kind {
        FieldKind::DateTime if Day::parse(v).is_some() => v.get(11..).unwrap_or(""),
        FieldKind::DateTime => "",
        _ => v,
    }
}

/// `value` with its time set to `clock`: the date, fraction and zone stay; a date-time
/// without a date gets `today`.
pub fn with_clock(value: &str, clock: Clock, kind: &FieldKind, today: Option<Day>) -> String {
    let end = Clock::parse(time_part(value, kind)).map_or("", |(_, rest)| rest);
    match (kind, Day::parse(value).or(today)) {
        (FieldKind::DateTime, Some(day)) => format!("{} {}{}", day.text(), clock.text(), end),
        _ => format!("{}{}", clock.text(), end),
    }
}

#[cfg(test)]
mod tests {
    use super::{with_clock, Clock};
    use crate::domain::DbKind;
    use crate::ui::views::data::form_fields::{Day, FieldKind};

    /// The value stored for `text`; panics when it isn't one.
    fn stored(kind: &FieldKind, db: DbKind, text: &str) -> Option<String> {
        kind.read(db, text).unwrap_or_else(|| panic!("{text:?} isn't a {kind:?}"))
    }

    fn fits(kind: &FieldKind, text: &str) -> bool {
        kind.read(DbKind::PostgreSql, text).is_some()
    }

    #[test]
    fn booleans_are_stored_the_way_the_server_spells_them() {
        let b = FieldKind::Bool;
        assert_eq!(stored(&b, DbKind::PostgreSql, "TRUE").as_deref(), Some("t"));
        assert_eq!(stored(&b, DbKind::SqlServer, "no").as_deref(), Some("0"));
        assert_eq!(stored(&b, DbKind::MySql, "2").as_deref(), Some("2"));
        assert_eq!(b.read(DbKind::PostgreSql, "2"), None);
        assert_eq!(stored(&b, DbKind::MySql, ""), None);
        assert_eq!(b.options(DbKind::MySql), [("1".to_string(), "true".to_string()), ("0".to_string(), "false".to_string())]);
    }

    #[test]
    fn numbers_and_choices() {
        assert_eq!(stored(&FieldKind::Integer, DbKind::MySql, " -12 ").as_deref(), Some("-12"));
        assert!(!fits(&FieldKind::Integer, "-") && !fits(&FieldKind::Integer, "1.5"));
        assert!(fits(&FieldKind::Decimal, "2.5e-3") && !fits(&FieldKind::Decimal, "1,5"));
        let choice = FieldKind::Choice(vec!["New".into(), "Done".into()]);
        assert_eq!(stored(&choice, DbKind::MySql, "done").as_deref(), Some("Done"));
        assert_eq!(stored(&choice, DbKind::MySql, ""), None);
        assert!(!fits(&choice, "other"));
        let with_empty = FieldKind::Choice(vec![String::new(), "a".into()]);
        assert_eq!(stored(&with_empty, DbKind::MySql, "").as_deref(), Some(""));
        assert_eq!(stored(&FieldKind::Text, DbKind::MySql, "").as_deref(), Some(""));
        assert!(!fits(&FieldKind::ReadOnly, "x"));
    }

    #[test]
    fn dates_and_times() {
        let (date, dt, time) = (FieldKind::Date, FieldKind::DateTime, FieldKind::Time);
        assert!(fits(&date, "2024-02-29") && !fits(&date, "2025-02-29") && !fits(&date, "21/06/2025"));
        for ok in ["2025-06-21", "2025-06-21 11:50", "2025-06-21T11:50:14Z", "2025-06-21 11:50:14.63+07", "2025-06-21 11:50:14 +07:00", "infinity"] {
            assert!(fits(&dt, ok), "{ok}");
        }
        for bad in ["2025-06-21 25:00", "2025-06-21 11:60", "2025-06-21x", "11:50", "2025-06-21 11:50 soon"] {
            assert!(!fits(&dt, bad), "{bad}");
        }
        assert!(fits(&time, "11:50") && fits(&time, "-838:59:59") && !fits(&time, "11") && !fits(&time, "1:2"));
    }

    #[test]
    fn setting_the_clock_keeps_the_rest_of_the_value() {
        let clock = Clock { hour: 9, minute: 5, second: 0 };
        let today = Day::parse("2026-12-16");
        assert_eq!(with_clock("2025-06-21 11:50:14.63+07", clock, &FieldKind::DateTime, today), "2025-06-21 09:05:00.63+07");
        assert_eq!(with_clock("2025-06-21", clock, &FieldKind::DateTime, today), "2025-06-21 09:05:00");
        assert_eq!(with_clock("", clock, &FieldKind::DateTime, today), "2026-12-16 09:05:00");
        assert_eq!(with_clock("11:50", clock, &FieldKind::Time, today), "09:05:00");
        assert_eq!(Clock::of("2025-06-21 11:50:14", &FieldKind::DateTime), Clock { hour: 11, minute: 50, second: 14 });
        assert!(!Clock::of("30:00:00", &FieldKind::Time).in_a_day());
    }
}
