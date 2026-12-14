//! What a SQL Server dump must create before its tables: the database's own schemas
//! and its user-defined (alias) types, such as `CREATE TYPE dbo.Stamp FROM datetime2(3)`.
//! Each one is skipped when it already exists, so a dump runs again over its own copy.

use super::driver::{number, text, Driver};
use super::mssql::Conn;
use super::mssql_cells::column_type;
use super::DbError;
use crate::domain::{FieldDef, Row};

/// User schemas, without dbo, guest, INFORMATION_SCHEMA, sys and the fixed role schemas.
const SCHEMAS_SQL: &str = "SELECT name FROM sys.schemas WHERE schema_id > 4 AND schema_id < 16384 ORDER BY name";
/// Alias types with their base type; table types only appear in routine parameters,
/// which a dump doesn't hold.
const TYPES_SQL: &str = "SELECT SCHEMA_NAME(t.schema_id), t.name, TYPE_NAME(t.system_type_id), t.max_length, t.precision, t.scale, t.is_nullable \
    FROM sys.types t WHERE t.is_user_defined = 1 AND t.is_table_type = 0 ORDER BY 1, 2";

/// `[name]`.
fn quote(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

fn lit(s: &str) -> String {
    format!("N'{}'", s.replace('\'', "''"))
}

pub(super) fn prelude(d: &mut dyn Driver, db: &str) -> Result<Vec<String>, DbError> {
    let schemas = d.rows(db, SCHEMAS_SQL)?;
    let types = d.rows(db, TYPES_SQL)?;
    Ok(schemas.iter().map(|r| schema_statement(&text(&r[0]))).chain(types.iter().map(type_statement)).collect())
}

/// The file at `path` on the server's computer, in one piece (`OPENROWSET(BULK …)`,
/// which needs the ADMINISTER BULK OPERATIONS permission). The grids' cells shorten
/// binary values, so this reads the raw column.
pub(super) async fn read_file(client: &mut Conn, path: &str) -> Result<Vec<u8>, DbError> {
    let sql = format!("SELECT BulkColumn FROM OPENROWSET(BULK {}, SINGLE_BLOB) AS f", lit(path));
    let err = |e: tiberius::error::Error| DbError::Query(e.to_string());
    let row = client.simple_query(sql).await.map_err(err)?.into_row().await.map_err(err)?;
    let bytes = row.as_ref().map(|r| r.try_get::<&[u8], _>(0)).transpose().map_err(err)?.flatten();
    bytes.map(<[u8]>::to_vec).ok_or_else(|| DbError::Query(format!("The server sent nothing for {}", path)))
}

/// CREATE SCHEMA has to be alone in its batch, so it runs through EXEC.
pub(super) fn schema_statement(name: &str) -> String {
    let create = format!("CREATE SCHEMA {}", quote(name));
    format!("IF SCHEMA_ID({}) IS NULL EXEC({})", lit(name), lit(&create))
}

/// A row of [`TYPES_SQL`] as its CREATE TYPE, sized the way columns are.
pub(super) fn type_statement(r: &Row) -> String {
    let (schema, name, base) = (text(&r[0]), text(&r[1]), text(&r[2]));
    let (ty, length, decimals) = column_type(&base, number(&r[3]).unwrap_or(0), &text(&r[4]), &text(&r[5]));
    let base = FieldDef { ty, length, decimals, ..Default::default() }.type_text();
    let null = if text(&r[6]) == "0" { "NOT NULL" } else { "NULL" };
    let full = format!("{}.{}", quote(&schema), quote(&name));
    format!("IF TYPE_ID({}) IS NULL CREATE TYPE {} FROM {} {}", lit(&full), full, base, null)
}

#[cfg(test)]
mod tests {
    use super::{schema_statement, type_statement};

    fn row(cells: &[&str]) -> Vec<Option<String>> {
        cells.iter().map(|c| Some(c.to_string())).collect()
    }

    #[test]
    fn alias_types_are_created_from_their_sized_base_type() {
        assert_eq!(
            type_statement(&row(&["dbo", "LastChangedDateTime_type", "datetime2", "8", "27", "3", "1"])),
            "IF TYPE_ID(N'[dbo].[LastChangedDateTime_type]') IS NULL CREATE TYPE [dbo].[LastChangedDateTime_type] FROM datetime2(3) NULL"
        );
        assert_eq!(type_statement(&row(&["hr", "Name", "nvarchar", "100", "0", "0", "0"])), "IF TYPE_ID(N'[hr].[Name]') IS NULL CREATE TYPE [hr].[Name] FROM nvarchar(50) NOT NULL");
        assert!(type_statement(&row(&["dbo", "Money", "decimal", "9", "18", "2", "1"])).contains("FROM decimal(18,2) NULL"));
        assert!(type_statement(&row(&["dbo", "Blob", "varbinary", "-1", "0", "0", "1"])).contains("FROM varbinary(max) NULL"));
        assert!(type_statement(&row(&["dbo", "Flag", "bit", "1", "1", "0", "1"])).contains("FROM bit NULL"));
    }

    #[test]
    fn schemas_are_made_alone_in_their_batch() {
        // EXEC runs `CREATE SCHEMA [o'k]`.
        assert_eq!(schema_statement("o'k"), "IF SCHEMA_ID(N'o''k') IS NULL EXEC(N'CREATE SCHEMA [o''k]')");
    }
}
