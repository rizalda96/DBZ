//! SQL Server's own dump format: a full backup (`.bak`) made with `BACKUP DATABASE` and
//! read back with `RESTORE DATABASE`. The server keeps every object exactly as it is
//! (user-defined types, triggers, permissions…), so nothing is translated to SQL and
//! back. A backup comes back to this computer over the connection; a restore reads a
//! file on the server's computer, where a bare file name means its backup folder.

use crate::db::{DbError, Driver};
use crate::domain::{ResultSet, Row};
use crate::shared::sanitize;

use super::ArchivePart;

/// Backup and restore run from here: RESTORE needs the target database unused.
const MASTER: &str = "master";
/// `RESTORE HEADERONLY`'s BackupType of a full database backup.
const FULL_BACKUP: &str = "1";

/// A full, copy-only backup of `db`, saved at `dest` on this computer. The server writes
/// it into its own backup folder (the one folder its service account surely may use),
/// DBZ reads it back over the connection and saves it, and the server's copy is
/// deleted. Copy-only leaves the server's own backup chain as it was.
pub(super) fn backup(d: &mut dyn Driver, db: &str, dest: &str, part: ArchivePart) -> Result<String, DbError> {
    if part == ArchivePart::StructureOnly {
        return Err(DbError::Invalid("A SQL Server backup always holds the data; use a SQL dump for the structure alone.".into()));
    }
    let mut refused = vec![];
    let dirs = staging_dirs(d);
    let last = dirs.len() - 1;
    for (i, dir) in dirs.into_iter().enumerate() {
        match backup_and_fetch(d, db, dir.as_deref(), i == last) {
            Ok(bytes) => {
                super::write_file(dest, &bytes)?;
                return Ok(format!("Backed up {} to {} ({})", db, dest, size_text(bytes.len())));
            }
            // The server can't make a backup at all: no other folder will help.
            Err(Fetch::Backup(e)) if i == 0 => return Err(e),
            Err(Fetch::Backup(e) | Fetch::Read(e)) => refused.push(e.to_string()),
        }
    }
    let all = refused.join("\n");
    let hint = if all.contains("bulk load") {
        "\n\nYour login may make backups but not read files back: that needs the ADMINISTER BULK OPERATIONS permission (or the bulkadmin role). Ask the server's DBA to grant it, or to copy the file above to you."
    } else {
        "\n\nThe last backup above is left on the server's computer, if you can copy it from there."
    };
    Err(DbError::Query(format!("The server made the backup but couldn't send it to DBZ:\n{}{}", all, hint)))
}

/// Where the server writes a backup before sending it: its own backup folder (None),
/// then, on Windows, the public documents folder. A Windows login reads the file back
/// as that Windows user, who usually may not open the server's backup folder; the
/// public folder is one both may use. The file is there only until it has been read.
fn staging_dirs(d: &mut dyn Driver) -> Vec<Option<String>> {
    // sys.dm_os_host_info is from SQL Server 2017; older servers only run on Windows.
    let platform = d.rows(MASTER, "SELECT host_platform FROM sys.dm_os_host_info").ok().and_then(|r| r.into_iter().next()?.into_iter().next().flatten());
    let windows = platform.is_none_or(|p| p.eq_ignore_ascii_case("Windows"));
    let mut dirs = vec![None];
    if windows {
        dirs.push(Some(PUBLIC_DIR.to_string()));
    }
    dirs
}

const PUBLIC_DIR: &str = "C:\\Users\\Public\\Documents";

/// Why a backup didn't come back.
enum Fetch {
    Backup(DbError),
    Read(DbError),
}

/// A backup of `db` written in `dir` (None: the server's backup folder), read back and
/// deleted on the server; with `keep_unread`, a file that couldn't be read stays.
fn backup_and_fetch(d: &mut dyn Driver, db: &str, dir: Option<&str>, keep_unread: bool) -> Result<Vec<u8>, Fetch> {
    let name = server_temp_name(db);
    let path = dir.map_or_else(|| name.clone(), |dir| join(dir, &name));
    d.query(MASTER, &backup_sql(db, &path)).map_err(|e| Fetch::Backup(with_hint(e, &path)))?;
    // A bare name went into the server's backup folder; msdb says which that is.
    let on_server = written_to(d, db).filter(|p| p.ends_with(&name)).unwrap_or(path);
    let read = d.read_server_file(&on_server);
    if read.is_ok() || !keep_unread {
        // A leftover file is only clutter; whether the backup came back is what matters.
        let _ = d.query(MASTER, &format!("EXEC master.sys.xp_delete_file 0, {}", lit(&on_server)));
    }
    read.map_err(|e| Fetch::Read(DbError::Query(format!("{}: {}", on_server, e))))
}

/// A file name of its own in the server's backup folder.
fn server_temp_name(db: &str) -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis());
    format!("dbz-{}-{}.bak", sanitize(db).replace(' ', "_"), ms)
}

fn size_text(bytes: usize) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b.div_ceil(1024)),
    }
}

/// Replaces `db` with the newest full backup in `path`, creating it when it doesn't
/// exist. A file on this computer, when the server runs here too, is copied first to
/// where the server's service account may read it (it can't open the user's own
/// folders) and the copy is deleted afterwards.
pub(super) fn restore(d: &mut dyn Driver, db: &str, path: &str) -> Result<String, DbError> {
    let here = std::path::Path::new(path).is_file();
    if !here || !server_is_here(d) {
        return restore_from(d, db, path).map_err(|e| if here { not_on_server(e, d) } else { e });
    }
    let staged = join(PUBLIC_DIR, &format!("dbz-restore-{}", server_temp_name(db)));
    std::fs::copy(path, &staged).map_err(|e| DbError::Io(format!("Could not copy {} to {} for the server to read: {}", path, staged, e)))?;
    let result = restore_from(d, db, &staged);
    // Only a leftover copy in the public folder if this fails.
    let _ = std::fs::remove_file(&staged);
    result.map(|_| format!("Restored {} into {}", path, db))
}

/// Whether the server runs on this computer (and on Windows, where the public folder is).
fn server_is_here(d: &mut dyn Driver) -> bool {
    let Ok(this) = std::env::var("COMPUTERNAME") else { return false };
    let server = d.rows(MASTER, "SELECT CAST(SERVERPROPERTY('MachineName') AS nvarchar(256))").ok().and_then(|r| r.into_iter().next()?.into_iter().next().flatten());
    server.is_some_and(|s| s.trim().eq_ignore_ascii_case(this.trim()))
}

/// A file found on this computer that the (other) server couldn't open.
fn not_on_server(e: DbError, d: &mut dyn Driver) -> DbError {
    let server = d.rows(MASTER, "SELECT CAST(SERVERPROPERTY('MachineName') AS nvarchar(256))").ok().and_then(|r| r.into_iter().next()?.into_iter().next().flatten()).unwrap_or_else(|| "another computer".into());
    DbError::Query(format!("{}\n\nThe file is on this computer, but this SQL Server runs on {}, and SQL Server can only restore files on its own computer. Copy the .bak there first (e.g. into its backup folder) and give that path.", e, server))
}

fn restore_from(d: &mut dyn Driver, db: &str, path: &str) -> Result<String, DbError> {
    let header = d.first_set(MASTER, &format!("RESTORE HEADERONLY FROM DISK = {}", lit(path))).map_err(|e| with_hint(e, path))?;
    let position = newest_full(&header)?;
    let list = d.first_set(MASTER, &format!("RESTORE FILELISTONLY FROM DISK = {} WITH FILE = {}", lit(path), position))?;
    let files = backup_files(&list)?;
    let existing: Vec<(char, String)> = d.rows(MASTER, &format!("SELECT type, physical_name FROM sys.master_files WHERE database_id = DB_ID({}) ORDER BY file_id", lit(db)))?.iter().map(existing_file).collect();
    let dirs = default_dirs(d)?;
    let moves = plan_moves(db, &files, &existing, &dirs);
    let replace = !existing.is_empty();
    if replace {
        // Other sessions (DBZ's own tabs too) are disconnected; their open work is rolled back.
        d.query(MASTER, &format!("ALTER DATABASE {} SET SINGLE_USER WITH ROLLBACK IMMEDIATE", ident(db)))?;
    }
    let result = d.query(MASTER, &restore_sql(db, path, position, &moves, replace));
    if replace {
        // The restored database takes its access from the backup; this puts it back if
        // the restore failed. It fails only when the database is gone or still restoring.
        let _ = d.query(MASTER, &format!("ALTER DATABASE {} SET MULTI_USER", ident(db)));
    }
    result.map_err(|e| with_hint(e, path))?;
    Ok(format!("Restored {} into {}", path, db))
}

/// `[name]`, for database names (which may hold a dot).
fn ident(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

fn lit(s: &str) -> String {
    format!("N'{}'", s.replace('\'', "''"))
}

pub(super) fn backup_sql(db: &str, path: &str) -> String {
    format!("BACKUP DATABASE {} TO DISK = {} WITH COPY_ONLY, INIT, SKIP, NAME = N'DBZ backup'", ident(db), lit(path))
}

pub(super) fn restore_sql(db: &str, path: &str, position: u32, moves: &[(String, String)], replace: bool) -> String {
    let mut with = vec![format!("FILE = {}", position)];
    with.extend(moves.iter().map(|(logical, physical)| format!("MOVE {} TO {}", lit(logical), lit(physical))));
    if replace {
        with.push("REPLACE".into());
    }
    with.push("RECOVERY".into());
    format!("RESTORE DATABASE {} FROM DISK = {} WITH {}", ident(db), lit(path), with.join(", "))
}

/// Where the server says the backup went: a bare file name becomes its full path.
fn written_to(d: &mut dyn Driver, db: &str) -> Option<String> {
    let sql = format!(
        "SELECT TOP 1 f.physical_device_name FROM msdb.dbo.backupset s JOIN msdb.dbo.backupmediafamily f ON f.media_set_id = s.media_set_id WHERE s.database_name = {} ORDER BY s.backup_set_id DESC",
        lit(db)
    );
    d.rows(MASTER, &sql).ok()?.into_iter().next()?.into_iter().next().flatten()
}

/// The commonest failure: the server's service account can't reach the path.
fn with_hint(e: DbError, path: &str) -> DbError {
    let msg = e.to_string();
    let hint = if msg.contains("error 5(") || msg.contains("Access is denied") {
        "The SQL Server service account can't use that folder. Use a file name alone (the server's backup folder), or a folder that service may write to."
    } else if msg.contains("error 3(") || msg.contains("error 2(") {
        "The path is read on the SQL Server's computer, and it doesn't exist there."
    } else {
        return e;
    };
    DbError::Query(format!("{}\n\n{} ({})", msg, hint, path))
}

/// The column called `name` in a RESTORE result.
fn col(rs: &ResultSet, name: &str) -> Result<usize, DbError> {
    rs.columns.iter().position(|c| c.eq_ignore_ascii_case(name)).ok_or_else(|| DbError::Query(format!("The server's RESTORE answer has no {} column", name)))
}

/// The position in the file of its newest full database backup.
pub(super) fn newest_full(header: &ResultSet) -> Result<u32, DbError> {
    let (kind, pos) = (col(header, "BackupType")?, col(header, "Position")?);
    let cell = |r: &Row, i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    header
        .rows
        .iter()
        .filter(|r| cell(r, kind).trim() == FULL_BACKUP)
        .filter_map(|r| cell(r, pos).trim().parse().ok())
        .max()
        .ok_or_else(|| DbError::Invalid("The file holds no full database backup.".into()))
}

/// A file of the backed-up database: its logical name and type (D data, L log,
/// S FILESTREAM, F full-text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BackupFile {
    pub logical: String,
    pub kind: char,
}

pub(super) fn backup_files(list: &ResultSet) -> Result<Vec<BackupFile>, DbError> {
    let (name, kind) = (col(list, "LogicalName")?, col(list, "Type")?);
    let cell = |r: &Row, i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    Ok(list.rows.iter().map(|r| BackupFile { logical: cell(r, name), kind: cell(r, kind).trim().chars().next().unwrap_or('D') }).collect())
}

/// A row of `sys.master_files` as (type letter, path): 0 rows, 1 log, 2 FILESTREAM, 4 full-text.
fn existing_file(r: &Row) -> (char, String) {
    let kind = match r.first().cloned().flatten().unwrap_or_default().trim() {
        "1" => 'L',
        "2" => 'S',
        "4" => 'F',
        _ => 'D',
    };
    (kind, r.get(1).cloned().flatten().unwrap_or_default())
}

/// The server's default folders for new data and log files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dirs {
    pub data: String,
    pub log: String,
}

/// From the server's settings; servers too old to report them use the folder of
/// `master`'s data file.
fn default_dirs(d: &mut dyn Driver) -> Result<Dirs, DbError> {
    let sql = "SELECT CAST(SERVERPROPERTY('InstanceDefaultDataPath') AS nvarchar(4000)), CAST(SERVERPROPERTY('InstanceDefaultLogPath') AS nvarchar(4000)), \
        (SELECT physical_name FROM sys.master_files WHERE database_id = 1 AND file_id = 1)";
    let row = d.rows(MASTER, sql)?.into_iter().next().unwrap_or_default();
    let get = |i: usize| row.get(i).cloned().flatten().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let master_dir = get(2).map(|m| parent(&m).to_string()).unwrap_or_default();
    let data = get(0).unwrap_or_else(|| master_dir.clone());
    let log = get(1).unwrap_or_else(|| data.clone());
    Ok(Dirs { data, log })
}

/// Where each backed-up file goes: the k-th file of a type takes the place of the
/// database's k-th file of that type, else a new file named after the database in the
/// default folder.
pub(super) fn plan_moves(db: &str, files: &[BackupFile], existing: &[(char, String)], dirs: &Dirs) -> Vec<(String, String)> {
    let base = sanitize(db);
    let mut seen: Vec<char> = vec![];
    files
        .iter()
        .map(|f| {
            let k = seen.iter().filter(|&&c| c == f.kind).count();
            seen.push(f.kind);
            let current = existing.iter().filter(|(c, _)| *c == f.kind).nth(k).map(|(_, p)| p.clone());
            (f.logical.clone(), current.unwrap_or_else(|| new_file(&base, f, k, dirs)))
        })
        .collect()
}

fn new_file(base: &str, f: &BackupFile, k: usize, dirs: &Dirs) -> String {
    let logical = sanitize(&f.logical);
    let (dir, name) = match (f.kind, k) {
        ('L', 0) => (&dirs.log, format!("{}_log.ldf", base)),
        ('L', _) => (&dirs.log, format!("{}_{}.ldf", base, logical)),
        ('D', 0) => (&dirs.data, format!("{}.mdf", base)),
        ('D', _) => (&dirs.data, format!("{}_{}.ndf", base, logical)),
        // FILESTREAM and full-text files are folders.
        _ => (&dirs.data, format!("{}_{}", base, logical)),
    };
    join(dir, &name)
}

/// `dir` and `file` with the server's separator: `/` on Linux servers, `\` on Windows.
pub(super) fn join(dir: &str, file: &str) -> String {
    let sep = if dir.contains('/') && !dir.contains('\\') { '/' } else { '\\' };
    let dir = dir.trim_end_matches(['\\', '/']);
    if dir.is_empty() {
        return file.to_string();
    }
    format!("{}{}{}", dir, sep, file)
}

/// The folder part of a path, either separator.
fn parent(path: &str) -> &str {
    path.rfind(['\\', '/']).map_or("", |i| &path[..i])
}

#[cfg(test)]
#[path = "mssql_backup_tests.rs"]
mod tests;
