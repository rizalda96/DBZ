//! Query results as plain text cells.

use std::cmp::Ordering;
use std::time::{Duration, SystemTime};

/// One value; `None` is SQL NULL.
pub type Cell = Option<String>;
pub type Row = Vec<Cell>;

#[derive(Clone, Debug, Default)]
pub struct ResultSet {
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    pub affected: u64,
    /// The statement that produced this set (for the Message tab).
    pub statement: String,
    pub has_rows: bool,
}

/// How one statement of a script went, for the query tab's Summary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatementRun {
    pub statement: String,
    /// `OK`, `Affected rows: 3`, `OK, 12 row(s) returned` or the server's error.
    pub message: String,
    pub failed: bool,
    pub elapsed: Duration,
}

impl StatementRun {
    /// A statement that ran and gave `sets`.
    pub fn done(statement: &str, sets: &[ResultSet], elapsed: Duration) -> Self {
        let rows = sets.iter().filter(|s| s.has_rows).map(|s| s.rows.len()).sum::<usize>();
        let affected = sets.iter().map(|s| s.affected).sum::<u64>();
        let message = match (sets.iter().any(|s| s.has_rows), affected) {
            (true, _) => format!("OK, {} row(s) returned", rows),
            (false, 0) => "OK".to_string(),
            (false, n) => format!("Affected rows: {}", n),
        };
        StatementRun { statement: statement.to_string(), message, failed: false, elapsed }
    }

    pub fn failed(statement: &str, error: String, elapsed: Duration) -> Self {
        StatementRun { statement: statement.to_string(), message: error, failed: true, elapsed }
    }
}

/// A whole script run: each statement, when it started and how long it all took.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptRun {
    pub statements: Vec<StatementRun>,
    pub started: SystemTime,
    pub elapsed: Duration,
}

impl ScriptRun {
    pub fn succeeded(&self) -> usize {
        self.statements.iter().filter(|s| !s.failed).count()
    }

    pub fn errors(&self) -> usize {
        self.statements.iter().filter(|s| s.failed).count()
    }
}

/// First column of the first row of the first set, e.g. the answer to `SELECT COUNT(*)`.
pub fn first_cell(sets: &[ResultSet]) -> Option<String> {
    sets.first()?.rows.first()?.first()?.clone()
}

/// Order of two values when sorting a result: NULL first, numbers by value, other
/// text case-insensitively (dates in ISO form sort by date that way too).
pub fn compare_cells(a: &Cell, b: &Cell) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => match (x.trim().parse::<f64>(), y.trim().parse::<f64>()) {
            (Ok(p), Ok(q)) => p.total_cmp(&q),
            _ => x.to_lowercase().cmp(&y.to_lowercase()).then_with(|| x.cmp(y)),
        },
    }
}

/// Sorts `rows` by column `col`; rows with equal values keep their order.
pub fn sort_rows(rows: &mut [Row], col: usize, desc: bool) {
    rows.sort_by(|a, b| {
        let order = compare_cells(a.get(col).unwrap_or(&None), b.get(col).unwrap_or(&None));
        if desc {
            order.reverse()
        } else {
            order
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{sort_rows, ResultSet, Row, StatementRun};
    use std::time::Duration;

    #[test]
    fn statement_messages() {
        let t = Duration::ZERO;
        let rows = ResultSet { rows: vec![vec![None], vec![None]], has_rows: true, ..Default::default() };
        assert_eq!(StatementRun::done("SELECT", &[rows], t).message, "OK, 2 row(s) returned");
        assert_eq!(StatementRun::done("UPDATE", &[ResultSet { affected: 3, ..Default::default() }], t).message, "Affected rows: 3");
        assert_eq!(StatementRun::done("CREATE", &[], t).message, "OK");
        assert!(StatementRun::failed("x", "boom".into(), t).failed);
    }

    fn rows(values: &[Option<&str>]) -> Vec<Row> {
        values.iter().enumerate().map(|(i, v)| vec![Some(i.to_string()), v.map(str::to_string)]).collect()
    }

    fn column(rows: &[Row]) -> Vec<Option<&str>> {
        rows.iter().map(|r| r[1].as_deref()).collect()
    }

    #[test]
    fn numbers_sort_by_value_not_text() {
        let mut r = rows(&[Some("148"), Some("22"), Some("3525.57"), Some("-1")]);
        sort_rows(&mut r, 1, false);
        assert_eq!(column(&r), [Some("-1"), Some("22"), Some("148"), Some("3525.57")]);
        sort_rows(&mut r, 1, true);
        assert_eq!(column(&r), [Some("3525.57"), Some("148"), Some("22"), Some("-1")]);
    }

    #[test]
    fn nulls_first_and_text_ignores_case() {
        let mut r = rows(&[Some("keban"), None, Some("BRAM"), Some("2026-06-01")]);
        sort_rows(&mut r, 1, false);
        assert_eq!(column(&r), [None, Some("2026-06-01"), Some("BRAM"), Some("keban")]);
    }

    #[test]
    fn equal_values_keep_their_order() {
        let mut r = rows(&[Some("a"), Some("b"), Some("a")]);
        sort_rows(&mut r, 1, false);
        let ids: Vec<&str> = r.iter().map(|row| row[0].as_deref().unwrap_or_default()).collect();
        assert_eq!(ids, ["0", "2", "1"]);
    }
}
