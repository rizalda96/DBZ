//! SQL dump of a whole database: structure, optionally data, then views.

use super::write_file;
use crate::db::{DbError, Driver};
use crate::domain::{ConnConfig, TableInfo};
use crate::shared::now_string;
use crate::sql::{insert_row, Dialect};

const RULE: &str = "-- ----------------------------\n";

pub fn dump(driver: &mut dyn Driver, cfg: &ConnConfig, db: &str, path: &str, data: bool) -> Result<String, DbError> {
    let dialect = driver.dialect();
    let tables = driver.tables(db)?;
    let mut out = format!("-- DBZ SQL dump\n-- Connection: {} ({})\n-- Database: {}\n-- Date: {}\n\n", cfg.name, cfg.kind.label(), db, now_string());
    out.push_str(dialect.dump_prologue());
    out.push_str(&prelude(driver, db)?);
    let mut n_rows = 0;
    let base_tables: Vec<&TableInfo> = tables.iter().filter(|t| !t.is_view).collect();
    for t in &base_tables {
        out.push_str(&table_structure(driver, db, &t.name)?);
        if data {
            n_rows += table_records(driver, db, &t.name, &mut out)?;
        }
    }
    for t in tables.iter().filter(|t| t.is_view) {
        out.push_str(&format!("-- View structure for {}\n", t.name));
        if let Ok(d) = driver.ddl(db, &t.name, true) {
            out.push_str(&d);
            out.push_str(";\n");
            end_batch(dialect, &mut out);
        }
    }
    out.push_str(dialect.dump_epilogue());
    write_file(path, out)?;
    let records = if data { format!(" and {} record(s)", n_rows) } else { String::new() };
    Ok(format!("Dumped {} table(s){} from {} to {}", base_tables.len(), records, db, path))
}

/// What the tables need created first, as one batch; empty when there is nothing.
fn prelude(driver: &mut dyn Driver, db: &str) -> Result<String, DbError> {
    let stmts = driver.dump_prelude(db)?;
    if stmts.is_empty() {
        return Ok(String::new());
    }
    let mut out = format!("{RULE}-- Schemas and types
{RULE}");
    for s in stmts {
        out.push_str(&s);
        out.push_str(";\n");
    }
    end_batch(driver.dialect(), &mut out);
    Ok(out)
}

fn table_structure(driver: &mut dyn Driver, db: &str, table: &str) -> Result<String, DbError> {
    let drop = format!("DROP TABLE IF EXISTS {};\n", driver.dialect().quote_ident(table));
    let ddl = driver.ddl(db, table, false)?;
    let mut out = format!("{RULE}-- Table structure for {table}\n{RULE}{drop}{ddl}\n");
    end_batch(driver.dialect(), &mut out);
    Ok(out)
}

/// Closes a group of statements: a batch separator line where the server needs one,
/// then a blank line.
fn end_batch(dialect: &dyn Dialect, out: &mut String) {
    if let Some(sep) = dialect.batch_separator() {
        out.push_str(sep);
        out.push('\n');
    }
    out.push('\n');
}

/// Appends INSERTs for every row; returns how many.
fn table_records(driver: &mut dyn Driver, db: &str, table: &str, out: &mut String) -> Result<usize, DbError> {
    let dialect = driver.dialect();
    let rs = driver.first_set(db, &format!("SELECT * FROM {}", dialect.quote_ident(table)))?;
    if rs.rows.is_empty() {
        return Ok(0);
    }
    out.push_str(&format!("{RULE}-- Records of {table}\n{RULE}"));
    // Servers that refuse values for auto-number columns are told to take them here.
    let has_identity = dialect.identity_insert(table, true).is_some() && driver.columns(db, table)?.iter().any(|f| f.auto_inc);
    let identity = |on| dialect.identity_insert(table, on).filter(|_| has_identity);
    out.extend(identity(true).map(|s| format!("{};\n", s)));
    for r in &rs.rows {
        out.push_str(&format!("{};\n", insert_row(dialect, table, &rs.columns, r)));
    }
    out.extend(identity(false).map(|s| format!("{};\n", s)));
    end_batch(dialect, out);
    Ok(rs.rows.len())
}

#[cfg(test)]
#[path = "dump_tests.rs"]
mod tests;
