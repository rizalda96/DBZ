//! What kind of input each column gets in the grid and the form view, from its type, and
//! the date and number rules those inputs use. No egui here.

use crate::domain::{DbKind, FieldDef};

/// The input a column gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A tick box.
    Bool,
    /// Digits, right-aligned.
    Integer,
    /// A number with decimals, right-aligned.
    Decimal,
    /// A date with a calendar.
    Date,
    /// A date and time with a calendar for the date.
    DateTime,
    Time,
    /// One of these values.
    Choice(Vec<String>),
    /// Long text over several lines (text, JSON, XML).
    Long,
    Text,
    /// Set by the server; it can't be written.
    ReadOnly,
}

impl FieldKind {
    /// The kind for column `f` on a `db` server; a column DBZ doesn't know the type of is text.
    pub fn of(db: DbKind, f: Option<&FieldDef>) -> FieldKind {
        let Some(f) = f else { return FieldKind::Text };
        let ty = f.ty.trim().to_ascii_lowercase();
        let base = ty.trim_end_matches(" unsigned").trim_end_matches(" zerofill").trim();
        match base {
            // Not a time: SQL Server's row version, which it sets itself.
            "timestamp" | "rowversion" if db == DbKind::SqlServer => FieldKind::ReadOnly,
            "boolean" | "bool" => FieldKind::Bool,
            // Elsewhere a string of bits, which takes neither `t` nor a quoted `1`.
            "bit" if db == DbKind::SqlServer => FieldKind::Bool,
            // Shown with its currency sign and thousands separators.
            "money" if db == DbKind::PostgreSql => FieldKind::Text,
            "tinyint" if f.length.trim() == "1" => FieldKind::Bool,
            "integer" | "int" | "int2" | "int4" | "int8" | "smallint" | "bigint" | "tinyint" | "mediumint" | "serial" | "bigserial" | "smallserial" | "year" => FieldKind::Integer,
            "numeric" | "decimal" | "real" | "double precision" | "double" | "float" | "float4" | "float8" | "money" | "smallmoney" => FieldKind::Decimal,
            "date" => FieldKind::Date,
            "time" | "timetz" | "time with time zone" | "time without time zone" => FieldKind::Time,
            _ if base.starts_with("timestamp") || base.starts_with("datetime") || base == "smalldatetime" => FieldKind::DateTime,
            "enum" => FieldKind::Choice(enum_values(&f.length)),
            "text" | "mediumtext" | "longtext" | "tinytext" | "ntext" | "json" | "jsonb" | "xml" => FieldKind::Long,
            "varchar" | "nvarchar" | "varbinary" if f.length.trim().eq_ignore_ascii_case("max") => FieldKind::Long,
            _ => FieldKind::Text,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self, FieldKind::Integer | FieldKind::Decimal)
    }

    /// Whether `text` is on its way to a number of this kind: what may stay in the box
    /// while it is typed (`-`, `1.`, `1e` included).
    pub fn accepts(&self, text: &str) -> bool {
        let t = text.trim();
        let digits_and = |extra: &str| t.chars().enumerate().all(|(i, c)| c.is_ascii_digit() || (c == '-' && i == 0) || extra.contains(c));
        match self {
            FieldKind::Integer => digits_and(""),
            FieldKind::Decimal => digits_and(".eE+-") && t.matches('.').count() <= 1,
            _ => true,
        }
    }
}

/// `'a','b''c'` (MySQL's enum list) as its values.
fn enum_values(list: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = list.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' if quoted && chars.peek() == Some(&'\'') => {
                cur.push('\'');
                chars.next();
            }
            '\'' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ if quoted => cur.push(c),
            _ => {}
        }
    }
    if !cur.is_empty() || !out.is_empty() {
        out.push(cur);
    }
    out
}

/// What a tick means in the server's own spelling: PostgreSQL shows `t` / `f`.
pub fn bool_text(kind: DbKind, on: bool) -> &'static str {
    match (kind, on) {
        (DbKind::PostgreSql, true) => "t",
        (DbKind::PostgreSql, false) => "f",
        (_, true) => "1",
        (_, false) => "0",
    }
}

/// Whether a stored value reads as true.
pub fn is_true(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "t" | "true" | "1" | "y" | "yes" | "on")
}

/// A day of the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// The `YYYY-MM-DD` a value starts with.
    pub fn parse(v: &str) -> Option<Day> {
        let d = v.trim().get(..10)?;
        let (y, rest) = d.split_once('-')?;
        let (m, day) = rest.split_once('-')?;
        let day = Day { year: y.parse().ok()?, month: m.parse().ok()?, day: day.parse().ok()? };
        (day.month >= 1 && day.month <= 12 && day.day >= 1 && day.day <= days_in_month(day.year, day.month)).then_some(day)
    }

    pub fn text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

/// Weekday of the first of the month, 0 = Monday (Howard Hinnant's days-from-civil).
pub fn first_weekday(year: i32, month: u32) -> u32 {
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * m as i32 + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era as i64 * 146_097 + doe as i64 - 719_468;
    // 1970-01-01 was a Thursday.
    ((days + 3).rem_euclid(7)) as u32
}

/// `(year, month)` moved by `by` months.
pub fn add_months(year: i32, month: u32, by: i32) -> (i32, u32) {
    let n = year * 12 + month as i32 - 1 + by;
    (n.div_euclid(12), (n.rem_euclid(12) + 1) as u32)
}

/// `value` with its date set to `day`: the time part stays; a date-time without one
/// starts at midnight.
pub fn with_day(value: &str, day: Day, kind: &FieldKind) -> String {
    let v = value.trim();
    let rest = if Day::parse(v).is_some() { &v[10..] } else { "" };
    match (kind, rest) {
        (FieldKind::DateTime, "") => format!("{} 00:00:00", day.text()),
        _ => format!("{}{}", day.text(), rest),
    }
}

#[cfg(test)]
mod tests {
    use super::{add_months, first_weekday, with_day, Day, FieldKind};
    use crate::domain::{DbKind, FieldDef};

    fn kind(ty: &str, length: &str) -> FieldKind {
        kind_on(DbKind::MySql, ty, length)
    }

    fn kind_on(db: DbKind, ty: &str, length: &str) -> FieldKind {
        FieldKind::of(db, Some(&FieldDef { ty: ty.into(), length: length.into(), ..Default::default() }))
    }

    #[test]
    fn each_server_type_gets_its_input() {
        for (ty, len, want) in [
            ("boolean", "", FieldKind::Bool),
            ("tinyint", "1", FieldKind::Bool),
            ("tinyint", "4", FieldKind::Integer),
            ("int unsigned", "11", FieldKind::Integer),
            ("bigint", "", FieldKind::Integer),
            ("numeric", "10", FieldKind::Decimal),
            ("double precision", "", FieldKind::Decimal),
            ("float8", "", FieldKind::Decimal),
            ("date", "", FieldKind::Date),
            ("timestamp with time zone", "", FieldKind::DateTime),
            ("datetime2", "3", FieldKind::DateTime),
            ("time", "", FieldKind::Time),
            ("jsonb", "", FieldKind::Long),
            ("nvarchar", "max", FieldKind::Long),
            ("nvarchar", "50", FieldKind::Text),
            ("uuid", "", FieldKind::Text),
        ] {
            assert_eq!(kind(ty, len), want, "{ty}({len})");
        }
        assert_eq!(kind("enum", "'a','b''c',''"), FieldKind::Choice(vec!["a".into(), "b'c".into(), String::new()]));
        assert_eq!(FieldKind::of(DbKind::MySql, None), FieldKind::Text);
    }

    #[test]
    fn the_same_type_name_means_different_things_per_server() {
        assert_eq!(kind_on(DbKind::SqlServer, "timestamp", ""), FieldKind::ReadOnly);
        assert_eq!(kind_on(DbKind::PostgreSql, "timestamp", ""), FieldKind::DateTime);
        assert_eq!(kind_on(DbKind::SqlServer, "bit", ""), FieldKind::Bool);
        assert_eq!(kind_on(DbKind::PostgreSql, "bit", "8"), FieldKind::Text);
        assert_eq!(kind_on(DbKind::PostgreSql, "money", ""), FieldKind::Text);
        assert_eq!(kind_on(DbKind::SqlServer, "money", ""), FieldKind::Decimal);
    }

    #[test]
    fn number_boxes_keep_only_what_can_become_a_number() {
        let (int, dec) = (FieldKind::Integer, FieldKind::Decimal);
        assert!(int.accepts("-12") && int.accepts("") && int.accepts("-"));
        assert!(!int.accepts("1.5") && !int.accepts("1-") && !int.accepts("a"));
        assert!(dec.accepts("-1.") && dec.accepts("2.5e-3"));
        assert!(!dec.accepts("1.2.3") && !dec.accepts("x"));
        assert!(FieldKind::Text.accepts("anything"));
    }

    #[test]
    fn calendar_dates() {
        assert_eq!(Day::parse("2025-06-21 11:50:14+07"), Some(Day { year: 2025, month: 6, day: 21 }));
        assert_eq!(Day::parse("2025-02-30"), None);
        assert_eq!(Day::parse("21/06/2025"), None);
        // 2026-12-01 is a Tuesday; 2024-02-01 a Thursday.
        assert_eq!((first_weekday(2026, 12), first_weekday(2024, 2)), (1, 3));
        assert_eq!((add_months(2026, 12, 1), add_months(2026, 1, -1)), ((2027, 1), (2025, 12)));
        let day = Day { year: 2026, month: 1, day: 5 };
        assert_eq!(with_day("2025-06-21 11:50:14.63+07", day, &FieldKind::DateTime), "2026-01-05 11:50:14.63+07");
        assert_eq!(with_day("", day, &FieldKind::DateTime), "2026-01-05 00:00:00");
        assert_eq!(with_day("", day, &FieldKind::Date), "2026-01-05");
    }
}
