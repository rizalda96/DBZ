//! Moving data between a connection and files: export, import, SQL dumps, archive
//! dumps and restores (PostgreSQL's tools, SQL Server's own backups) and running SQL files, plus taking
//! over the saved connections of other tools and backing up DBZ's own. Export formats are [`Exporter`] strategies picked by [`ExportFormat`].

mod archive;
mod conn_backup;
mod conn_import;
mod csv;
mod dump;
mod export;
mod html;
mod import;
mod json;
mod mssql_backup;
mod run_file;
mod xlsx;

pub use self::csv::parse_csv;
pub use archive::{dump_archive, restore_archive, ArchivePart};
pub use conn_backup::{read_backup, write_backup, BACKUP_EXTENSION, MIN_PASSPHRASE};
pub use conn_import::{import_connections, ConnSource};
pub use dump::dump;
pub use export::{export, ExportFormat, ExportOptions, ExportSource, Exporter};
pub use import::{import, ImportOptions};
pub use run_file::run_file;

use crate::db::DbError;

fn read_file(path: &str) -> Result<String, DbError> {
    std::fs::read_to_string(path).map_err(|e| DbError::Io(format!("Could not read {}: {}", path, e)))
}

fn write_file(path: &str, contents: impl AsRef<[u8]>) -> Result<(), DbError> {
    std::fs::write(path, contents).map_err(|e| DbError::Io(format!("Could not write {}: {}", path, e)))
}
