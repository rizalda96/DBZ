//! Plain data types shared by every layer: connections, schema objects and result sets.
//! Nothing here depends on egui or on a database client.

mod activity;
mod ai;
mod connection;
mod database;
mod filter;
mod index_choices;
mod matview;
mod result;
mod schema;
mod sql_auth;
mod table_parts;

pub use activity::{ActivityEvent, EventKind};
pub use ai::{AiBackendKind, AiConfig, AiImage, AiTool, ChatMsg, DbRead, Role, Segment};
pub use connection::{ArchiveFormat, ConnConfig, DbKind};
pub use database::{DbChoices, DbCollation, DbFile, Extension, Filegroup, FilegroupKind, MssqlDatabase, NewDatabase, PgDatabase, PRIMARY_FILEGROUP};
pub use filter::{Arity, Condition, Filter, FilterEntry, FilterNode, FilterOp, Joiner};
pub use sql_auth::{Need, SqlAuth};
pub use matview::MatViewDef;
pub use index_choices::{Collation, IndexChoices, OpClass, SchemaName};
pub use result::{first_cell, sort_rows, Cell, ResultSet, Row, ScriptRun, StatementRun};
pub use schema::{FieldDef, RelationKind, RoutineInfo, TableInfo};
pub use table_parts::{CheckDef, ExcludeDef, ForeignKeyDef, IndexColumn, IndexDef, Part, RuleDef, TableOptions, TableParts, TriggerDef, UniqueDef};
