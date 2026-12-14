//! The `Driver` strategy and its factory.

use super::mssql::MssqlDriver;
use super::mysql::MySqlDriver;
use super::postgres::PgDriver;
use super::DbError;
use crate::domain::{Cell, ConnConfig, DbChoices, DbKind, FieldDef, IndexChoices, ResultSet, RoutineInfo, Row, TableInfo, TableParts};
use crate::sql::Dialect;

/// One open connection. Implementations own their client and are used from a single
/// worker thread.
pub trait Driver: Send {
    /// Run one or more statements in `db` and return every result set.
    fn query(&mut self, db: &str, sql: &str) -> Result<Vec<ResultSet>, DbError>;
    fn databases(&mut self) -> Result<Vec<String>, DbError>;
    fn tables(&mut self, db: &str) -> Result<Vec<TableInfo>, DbError>;
    fn routines(&mut self, db: &str) -> Result<Vec<RoutineInfo>, DbError>;

    /// Schemas inside `db`; empty on servers without schemas, whose tree then shows
    /// the object folders directly under the database.
    fn schemas(&mut self, _db: &str) -> Result<Vec<String>, DbError> {
        Ok(vec![])
    }

    fn columns(&mut self, db: &str, table: &str) -> Result<Vec<FieldDef>, DbError>;
    fn ddl(&mut self, db: &str, table: &str, is_view: bool) -> Result<String, DbError>;
    /// The CREATE statement of a function or procedure, as the server keeps it. On
    /// PostgreSQL only the overload `routine.args` names.
    fn routine_ddl(&mut self, db: &str, routine: &RoutineInfo) -> Result<String, DbError>;
    /// Indexes, constraints, triggers and options of `table`, for the designer.
    fn table_parts(&mut self, db: &str, table: &str) -> Result<TableParts, DbError>;

    /// Schemas, collations and operator classes index columns can use; empty on
    /// servers whose index columns have none of these.
    fn index_choices(&mut self, _db: &str) -> Result<IndexChoices, DbError> {
        Ok(IndexChoices::default())
    }

    /// Column names of a table a foreign key may reference: `table` in `schema`
    /// (PostgreSQL) or in database `schema` (MySQL); an empty `schema` means `db`'s own.
    fn ref_columns(&mut self, db: &str, schema: &str, table: &str) -> Result<Vec<String>, DbError>;

    /// Owners, templates, character sets, collations, … the New Database window offers.
    fn db_choices(&mut self) -> Result<DbChoices, DbError> {
        Ok(DbChoices::default())
    }
    fn users(&mut self) -> Result<ResultSet, DbError>;

    /// Statements a SQL dump runs before its tables, for what the tables need that the
    /// dump doesn't otherwise create (SQL Server's schemas and user-defined types).
    fn dump_prelude(&mut self, _db: &str) -> Result<Vec<String>, DbError> {
        Ok(vec![])
    }

    /// The bytes of a file on the server's own computer, read by the server (SQL
    /// Server's backups come back to DBZ this way).
    fn read_server_file(&mut self, _path: &str) -> Result<Vec<u8>, DbError> {
        Err(DbError::Invalid("This server can't send its files to DBZ.".into()))
    }
    fn dialect(&self) -> &'static dyn Dialect;

    /// Statements a script run should skip because this server can't run them.
    fn ignores(&self, _stmt: &str) -> bool {
        false
    }

    /// The first result set of `sql` (empty when there is none).
    fn first_set(&mut self, db: &str, sql: &str) -> Result<ResultSet, DbError> {
        Ok(self.query(db, sql)?.into_iter().next().unwrap_or_default())
    }

    fn rows(&mut self, db: &str, sql: &str) -> Result<Vec<Row>, DbError> {
        Ok(self.first_set(db, sql)?.rows)
    }
}

/// Opens a connection for `cfg`. This is the only place that chooses a driver.
pub fn open_driver(cfg: &ConnConfig) -> Result<Box<dyn Driver>, DbError> {
    match cfg.kind {
        DbKind::MySql | DbKind::MariaDb => Ok(Box::new(MySqlDriver::connect(cfg)?)),
        DbKind::PostgreSql => Ok(Box::new(PgDriver::connect(cfg)?)),
        DbKind::SqlServer => Ok(Box::new(MssqlDriver::connect(cfg)?)),
    }
}

/// Text of a catalogue cell, empty for NULL.
pub(super) fn text(c: &Cell) -> String {
    c.clone().unwrap_or_default()
}

/// A catalogue cell parsed as a number.
pub(super) fn number<T: std::str::FromStr>(c: &Cell) -> Option<T> {
    c.as_ref().and_then(|v| v.parse().ok())
}

/// Byte offset of `word` standing alone (whitespace around it) in an object's
/// definition text, at or after `from`. `word` is upper case; the match ignores case.
pub(super) fn find_word(s: &str, word: &str, from: usize) -> Option<usize> {
    let upper = s.to_ascii_uppercase();
    let alone = |at: usize| {
        let before = upper[..at].chars().next_back().is_none_or(char::is_whitespace);
        let after = upper[at + word.len()..].chars().next().is_none_or(char::is_whitespace);
        before && after
    };
    upper[from..].match_indices(word).map(|(i, _)| i + from).find(|at| alone(*at))
}
