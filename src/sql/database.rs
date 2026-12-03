//! What New Database runs: statements on the server, then some inside the new
//! database once it exists. Each dialect builds its own from a [`NewDatabase`].
//!
//! [`NewDatabase`]: crate::domain::NewDatabase

/// The statements that make a new database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbScript {
    /// Run where the connection starts, outside the new database.
    pub server: Vec<String>,
    /// Run in the new database (PostgreSQL's extensions).
    pub inside: Vec<String>,
}

impl DbScript {
    /// Every statement for SQL Preview; a note marks where the new database is used.
    pub fn preview(&self, db: &str) -> Vec<String> {
        let mut out = self.server.clone();
        for (i, s) in self.inside.iter().enumerate() {
            out.push(if i == 0 { format!("-- In database \"{}\":\n{}", db, s) } else { s.clone() });
        }
        out
    }
}

/// A name the server picks from a list (character set, collation, recovery model…)
/// cut down to letters, digits and `_`, so it can go into SQL unquoted.
pub(super) fn token(s: &str) -> String {
    s.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
}

/// `value` when it is one of `allowed` (any case), as `allowed` spells it.
pub(super) fn one_of(value: &str, allowed: &[&'static str]) -> Option<&'static str> {
    allowed.iter().copied().find(|a| a.eq_ignore_ascii_case(value.trim()))
}

#[cfg(test)]
mod tests {
    use super::{one_of, token, DbScript};

    #[test]
    fn tokens_and_lists_keep_sql_out() {
        assert_eq!(token(" utf8mb4_bin'; DROP x"), "utf8mb4_binDROPx");
        assert_eq!(one_of("full", &["SIMPLE", "FULL"]), Some("FULL"));
        assert_eq!(one_of("FULL; --", &["SIMPLE", "FULL"]), None);
    }

    #[test]
    fn preview_marks_the_new_database() {
        let s = DbScript { server: vec!["CREATE DATABASE \"a\"".into()], inside: vec!["CREATE EXTENSION x".into(), "CREATE EXTENSION y".into()] };
        assert_eq!(s.preview("a"), ["CREATE DATABASE \"a\"", "-- In database \"a\":\nCREATE EXTENSION x", "CREATE EXTENSION y"]);
    }
}
