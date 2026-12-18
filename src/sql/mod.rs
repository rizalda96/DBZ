//! SQL text generation. Everything that differs between servers goes through the
//! [`Dialect`] strategy; the rest (splitting, formatting) is shared.

mod batches;
mod beautify;
mod complete;
mod database;
mod dialect;
mod diff;
mod dml;
mod exclude_rule;
mod filter;
mod fold;
mod index_columns;
mod matview;
mod keywords;
mod line_comment;
mod mssql;
mod mssql_alter;
mod mssql_db;
mod mssql_parts;
mod mysql;
mod mysql_parts;
mod parts;
mod postgres;
mod postgres_db;
mod postgres_parts;
mod process_list;
mod read_guard;
mod split;
mod sql_tokens;
mod view_source;

pub use beautify::beautify;
pub use database::DbScript;
pub use dialect::{dialect_for, CapRows, Dialect, Explain, TableChange};
pub use mssql_db::{CONTAINMENTS, DB_SETTINGS, RECOVERY_MODELS};
pub use read_guard::{check_read, ReadKind};
pub use parts::{parts_sql, DesignerCaps, IndexParamSpec, OptionKind, OptionSpec, PartsChange, FK_ACTIONS};
pub use dml::{column_values, eq_condition, filtered_select, insert_row};
pub use filter::filter_sql;
pub use complete::{complete, insert_completion, typed_at, Catalog, Completion};
// Outside `sql` only tests name the kind; the editor reads it through `Completion::kind`.
#[cfg(test)]
pub use complete::ItemKind;
pub use exclude_rule::RULE_EVENTS;
pub use mssql_parts::EXECUTE_AS;
pub use view_source::{split_view, view_statement};
pub use matview::{create_matview, UNTITLED};
pub use index_columns::{index_column_ref, index_columns_text, parse_index_columns, NULLS_ORDERS, SORT_ORDERS};
pub use keywords::is_keyword;
pub use line_comment::toggle_line_comment;
pub use fold::{fold_regions, FoldRegion};
pub use mssql::MssqlDialect;
pub use mysql::MySqlDialect;
pub use postgres::PgDialect;
