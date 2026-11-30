//! Row-level statements shared by the data grid, export and dump.

use super::Dialect;
use crate::domain::Cell;

/// `INSERT INTO t (cols) VALUES (vals)` without a trailing semicolon.
pub fn insert_row(d: &dyn Dialect, table: &str, columns: &[String], row: &[Cell]) -> String {
    let cols: Vec<String> = columns.iter().map(|c| d.quote_ident(c)).collect();
    let vals: Vec<String> = row.iter().map(|v| d.literal(v)).collect();
    format!("INSERT INTO {} ({}) VALUES ({})", d.quote_ident(table), cols.join(", "), vals.join(", "))
}

/// `SELECT * FROM t [WHERE filter] [ORDER BY col ASC|DESC]`: every row the data grid shows
/// with its filter and sort, before paging. `filter` is the WHERE text the user typed.
pub fn filtered_select(d: &dyn Dialect, table: &str, filter: &str, order: Option<&(String, bool)>) -> String {
    let mut sql = format!("SELECT * FROM {}", d.quote_ident(table));
    let filter = filter.trim();
    if !filter.is_empty() {
        sql.push_str(&format!(" WHERE {}", filter));
    }
    if let Some((col, desc)) = order {
        sql.push_str(&format!(" ORDER BY {} {}", d.quote_ident(col), if *desc { "DESC" } else { "ASC" }));
    }
    sql
}

/// Up to `limit` different values of one column, sorted: the filter's suggested values.
pub fn column_values(d: &dyn Dialect, table: &str, column: &str, limit: usize) -> String {
    let col = d.quote_ident(column);
    format!("SELECT DISTINCT {col} FROM {} WHERE {col} IS NOT NULL ORDER BY {col}{}", d.quote_ident(table), d.page_clause(true, limit, 0))
}

/// `col = value`, or `col IS NULL` for a NULL value.
pub fn eq_condition(d: &dyn Dialect, column: &str, value: &Cell) -> String {
    let col = d.quote_ident(column);
    match value {
        None => format!("{} IS NULL", col),
        v => format!("{} = {}", col, d.literal(v)),
    }
}

#[cfg(test)]
mod tests {
    use super::{column_values, filtered_select};
    use crate::sql::PgDialect;

    #[test]
    fn filtered_select_adds_where_and_order_only_when_given() {
        assert_eq!(filtered_select(&PgDialect, "users", "  ", None), "SELECT * FROM \"users\"");
        let order = ("name".to_string(), true);
        assert_eq!(filtered_select(&PgDialect, "users", "age > 30", Some(&order)), "SELECT * FROM \"users\" WHERE age > 30 ORDER BY \"name\" DESC");
    }

    #[test]
    fn column_values_are_distinct_sorted_and_capped() {
        let sql = column_values(&PgDialect, "users", "city", 200);
        assert!(sql.starts_with("SELECT DISTINCT \"city\" FROM \"users\" WHERE \"city\" IS NOT NULL ORDER BY \"city\""));
        assert!(sql.contains("200"));
    }
}
