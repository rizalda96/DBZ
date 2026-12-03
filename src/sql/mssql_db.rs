//! SQL Server's CREATE DATABASE: files and filegroups, then owner, recovery model,
//! compatibility level, comment and the `SET` options as `ALTER DATABASE` statements.

use super::database::{one_of, token, DbScript};
use crate::domain::{DbFile, FilegroupKind, MssqlDatabase, NewDatabase, PRIMARY_FILEGROUP};

pub const RECOVERY_MODELS: &[&str] = &["SIMPLE", "FULL", "BULK_LOGGED"];
pub const CONTAINMENTS: &[&str] = &["NONE", "PARTIAL"];
const ON_OFF: &[&str] = &["ON", "OFF"];

/// An `ALTER DATABASE … SET` option of the Advanced page.
pub struct DbSetting {
    pub key: &'static str,
    pub label: &'static str,
    pub values: &'static [&'static str],
    /// The value alone is the clause (`SET READ_ONLY`), not `key value`.
    pub bare: bool,
}

const fn on_off(key: &'static str, label: &'static str) -> DbSetting {
    DbSetting { key, label, values: ON_OFF, bare: false }
}

/// In the order they run. Read-only comes last: nothing can change the database after it.
pub const DB_SETTINGS: &[DbSetting] = &[
    on_off("ANSI_NULL_DEFAULT", "ANSI NULL Default"),
    on_off("ANSI_NULLS", "ANSI NULLS Enabled"),
    on_off("ANSI_PADDING", "ANSI Padding Enabled"),
    on_off("ANSI_WARNINGS", "ANSI Warnings Enabled"),
    on_off("ARITHABORT", "Arithmetic Abort Enabled"),
    on_off("CONCAT_NULL_YIELDS_NULL", "Concatenate Null Yields Null"),
    on_off("NUMERIC_ROUNDABORT", "Numeric Round-Abort"),
    on_off("QUOTED_IDENTIFIER", "Quoted Identifiers Enabled"),
    on_off("RECURSIVE_TRIGGERS", "Recursive Triggers Enabled"),
    on_off("CURSOR_CLOSE_ON_COMMIT", "Close Cursor on Commit"),
    DbSetting { key: "CURSOR_DEFAULT", label: "Default Cursor", values: &["LOCAL", "GLOBAL"], bare: false },
    on_off("AUTO_CLOSE", "Auto Close"),
    on_off("AUTO_SHRINK", "Auto Shrink"),
    on_off("AUTO_CREATE_STATISTICS", "Auto Create Statistics"),
    on_off("AUTO_UPDATE_STATISTICS", "Auto Update Statistics"),
    on_off("AUTO_UPDATE_STATISTICS_ASYNC", "Auto Update Statistics Asynchronously"),
    on_off("ALLOW_SNAPSHOT_ISOLATION", "Allow Snapshot Isolation"),
    on_off("READ_COMMITTED_SNAPSHOT", "Read Committed Snapshot"),
    DbSetting { key: "PARAMETERIZATION", label: "Parameterization", values: &["SIMPLE", "FORCED"], bare: false },
    DbSetting { key: "PAGE_VERIFY", label: "Page Verify", values: &["CHECKSUM", "TORN_PAGE_DETECTION", "NONE"], bare: false },
    on_off("TRUSTWORTHY", "Trustworthy"),
    on_off("DB_CHAINING", "Cross-database Ownership Chaining"),
    DbSetting { key: "ACCESS", label: "Restrict Access", values: &["MULTI_USER", "SINGLE_USER", "RESTRICTED_USER"], bare: true },
    DbSetting { key: "UPDATABILITY", label: "Database Read-Only", values: &["READ_WRITE", "READ_ONLY"], bare: true },
];

fn ident(s: &str) -> String {
    format!("[{}]", s.trim().replace(']', "]]"))
}

fn literal(s: &str) -> String {
    format!("N'{}'", s.replace('\'', "''"))
}

pub(super) fn create_database(db: &NewDatabase) -> DbScript {
    let m = &db.mssql;
    let name = ident(&db.name);
    let mut create = format!("CREATE DATABASE {}", name);
    if let Some(c) = one_of(&m.containment, CONTAINMENTS) {
        create.push_str(&format!("\n  CONTAINMENT = {}", c));
    }
    create.push_str(&files_clause(m));
    let collation = token(&db.collation);
    if !collation.is_empty() {
        create.push_str(&format!("\n  COLLATE {}", collation));
    }
    let mut server = vec![create];
    if !db.owner.trim().is_empty() {
        server.push(format!("ALTER AUTHORIZATION ON DATABASE::{} TO {}", name, ident(&db.owner)));
    }
    server.extend(alters(m).into_iter().map(|clause| format!("ALTER DATABASE {} {}", name, clause)));
    if !db.comment.trim().is_empty() {
        server.push(format!("EXEC {}.sys.sp_addextendedproperty @name = N'MS_Description', @value = {}", name, literal(&db.comment)));
    }
    // After the comment: a read-only database can't take one.
    server.extend(settings(m).into_iter().map(|clause| format!("ALTER DATABASE {} SET {}", name, clause)));
    DbScript { server, inside: vec![] }
}

/// Recovery model, compatibility level and the filegroups no file was put in.
fn alters(m: &MssqlDatabase) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(r) = one_of(&m.recovery, RECOVERY_MODELS) {
        out.push(format!("SET RECOVERY {}", r));
    }
    let level: String = m.compat_level.trim().chars().filter(char::is_ascii_digit).collect();
    if !level.is_empty() {
        out.push(format!("SET COMPATIBILITY_LEVEL = {}", level));
    }
    let empty = m.filegroups.iter().filter(|g| !g.name.trim().is_empty() && !m.files.iter().any(|f| !f.log && f.group().eq_ignore_ascii_case(g.name.trim())));
    out.extend(empty.map(|g| format!("ADD FILEGROUP {}{}", ident(&g.name), contains(g.kind))));
    out
}

/// The `SET` clauses of the options the user chose, in [`DB_SETTINGS`] order.
fn settings(m: &MssqlDatabase) -> Vec<String> {
    let chosen = |s: &DbSetting| one_of(m.setting(s.key), s.values).map(|v| if s.bare { v.to_string() } else { format!("{} {}", s.key, v) });
    DB_SETTINGS.iter().filter_map(chosen).collect()
}

fn contains(kind: FilegroupKind) -> &'static str {
    match kind {
        FilegroupKind::Rows => "",
        FilegroupKind::FileStream => " CONTAINS FILESTREAM",
        FilegroupKind::MemoryOptimized => " CONTAINS MEMORY_OPTIMIZED_DATA",
    }
}

/// `ON PRIMARY (…), FILEGROUP [g] (…) LOG ON (…)`; empty when no file is listed.
fn files_clause(m: &MssqlDatabase) -> String {
    let named = |f: &&DbFile| !f.name.trim().is_empty();
    let data: Vec<&DbFile> = m.files.iter().filter(|f| !f.log).filter(named).collect();
    let logs: Vec<String> = m.files.iter().filter(|f| f.log).filter(named).map(|f| filespec(f, true)).collect();
    if data.is_empty() && logs.is_empty() {
        return String::new();
    }
    let mut groups: Vec<String> = Vec::new();
    for f in &data {
        if !groups.iter().any(|g| g.eq_ignore_ascii_case(f.group())) {
            groups.push(f.group().to_string());
        }
    }
    // PRIMARY holds the first file, so it comes first.
    groups.sort_by_key(|g| !g.eq_ignore_ascii_case(PRIMARY_FILEGROUP));
    let parts: Vec<String> = groups.iter().map(|g| filegroup(m, g, &data)).collect();
    let mut out = format!("\n  ON {}", parts.join(",\n  "));
    if !logs.is_empty() {
        out.push_str(&format!("\n  LOG ON {}", logs.join(",\n    ")));
    }
    out
}

/// One filegroup and its files.
fn filegroup(m: &MssqlDatabase, group: &str, data: &[&DbFile]) -> String {
    let def = m.filegroups.iter().find(|g| g.name.trim().eq_ignore_ascii_case(group));
    let kind = def.map(|g| g.kind).unwrap_or_default();
    let specs: Vec<String> = data.iter().filter(|f| f.group().eq_ignore_ascii_case(group)).map(|f| filespec(f, kind == FilegroupKind::Rows)).collect();
    let head = if group.eq_ignore_ascii_case(PRIMARY_FILEGROUP) {
        "PRIMARY".to_string()
    } else {
        let default = if def.is_some_and(|g| g.default) { " DEFAULT" } else { "" };
        format!("FILEGROUP {}{}{}", ident(group), contains(kind), default)
    };
    format!("{}\n    {}", head, specs.join(",\n    "))
}

/// `(NAME = …, FILENAME = …, SIZE = …, MAXSIZE = …, FILEGROWTH = …)`; FILESTREAM and
/// memory-optimized containers are folders without a size.
fn filespec(f: &DbFile, sized: bool) -> String {
    let mut parts = vec![format!("NAME = {}", literal(f.name.trim()))];
    let path = f.full_path();
    if !path.is_empty() {
        parts.push(format!("FILENAME = {}", literal(&path)));
    }
    let sizes = [("SIZE", &f.size, sized), ("MAXSIZE", &f.max_size, true), ("FILEGROWTH", &f.growth, sized)];
    parts.extend(sizes.iter().filter(|(_, _, on)| *on).filter_map(|(k, v, _)| size(v).map(|s| format!("{} = {}", k, s))));
    format!("({})", parts.join(", "))
}

/// "8" → "8MB"; "10%", "1GB" and "UNLIMITED" as they are; anything else is left out.
fn size(s: &str) -> Option<String> {
    let v = s.trim().to_ascii_uppercase();
    let digits = v.trim_end_matches(['K', 'M', 'G', 'T', 'B', '%']);
    let unit = &v[digits.len()..];
    match (v.as_str(), digits.parse::<u64>().is_ok(), unit) {
        ("UNLIMITED", _, _) => Some(v.clone()),
        (_, true, "") => Some(format!("{}MB", digits)),
        (_, true, "KB" | "MB" | "GB" | "TB" | "%") => Some(v.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
