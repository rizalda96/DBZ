//! A new database as the user fills in the New Database window, and what the server
//! offers for its drop-downs. Each server reads the fields it has: PostgreSQL the
//! `pg` part, SQL Server the `mssql` part, MySQL only the shared fields.

/// The New Database window's values. Blank text means "the server's default".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewDatabase {
    pub name: String,
    pub owner: String,
    /// PostgreSQL's encoding, MySQL's character set.
    pub charset: String,
    /// The collation (MySQL, SQL Server) or PostgreSQL's LC_COLLATE.
    pub collation: String,
    pub comment: String,
    pub pg: PgDatabase,
    pub mssql: MssqlDatabase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PgDatabase {
    pub template: String,
    /// LC_CTYPE ("Character Classification").
    pub ctype: String,
    pub tablespace: String,
    /// -1 means no limit.
    pub conn_limit: String,
    pub allow_conn: bool,
    pub is_template: bool,
    /// Created in the new database once it exists.
    pub extensions: Vec<Extension>,
}

impl Default for PgDatabase {
    fn default() -> Self {
        PgDatabase { template: String::new(), ctype: String::new(), tablespace: String::new(), conn_limit: "-1".into(), allow_conn: true, is_template: false, extensions: vec![] }
    }
}

/// An extension the server can install, at its default version.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extension {
    pub name: String,
    pub version: String,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MssqlDatabase {
    /// SIMPLE, FULL or BULK_LOGGED.
    pub recovery: String,
    pub compat_level: String,
    /// NONE or PARTIAL.
    pub containment: String,
    pub filegroups: Vec<Filegroup>,
    /// Empty: the server makes the data and log files in its default folders.
    pub files: Vec<DbFile>,
    /// `ALTER DATABASE … SET` options the user chose, as (option key, value).
    pub settings: Vec<(String, String)>,
}

/// What a SQL Server filegroup holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilegroupKind {
    #[default]
    Rows,
    FileStream,
    MemoryOptimized,
}

impl FilegroupKind {
    pub const ALL: [FilegroupKind; 3] = [FilegroupKind::Rows, FilegroupKind::FileStream, FilegroupKind::MemoryOptimized];

    pub fn label(self) -> &'static str {
        match self {
            FilegroupKind::Rows => "Rows",
            FilegroupKind::FileStream => "FILESTREAM",
            FilegroupKind::MemoryOptimized => "Memory Optimized Data",
        }
    }
}

/// A filegroup besides PRIMARY.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filegroup {
    pub name: String,
    pub kind: FilegroupKind,
    /// New tables go here when they don't name a filegroup.
    pub default: bool,
}

/// The filegroup data files go to when none is named.
pub const PRIMARY_FILEGROUP: &str = "PRIMARY";

/// A data or log file of a new SQL Server database. Sizes are as SQL Server writes
/// them ("8MB", "10%", "UNLIMITED"); blank leaves the server's default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbFile {
    /// Logical name.
    pub name: String,
    pub log: bool,
    /// Blank for PRIMARY; unused by log files.
    pub filegroup: String,
    /// The folder, and the file's name in it.
    pub path: String,
    pub file_name: String,
    pub size: String,
    pub growth: String,
    pub max_size: String,
}

impl DbFile {
    /// The filegroup it belongs to, PRIMARY when none is named.
    pub fn group(&self) -> &str {
        match self.filegroup.trim() {
            "" => PRIMARY_FILEGROUP,
            g => g,
        }
    }

    /// `path` and `file_name` joined with the separator `path` already uses.
    pub fn full_path(&self) -> String {
        let (path, file) = (self.path.trim(), self.file_name.trim());
        if path.is_empty() || path.ends_with(['\\', '/']) {
            return format!("{}{}", path, file);
        }
        let sep = if path.contains('/') && !path.contains('\\') { '/' } else { '\\' };
        format!("{}{}{}", path, sep, file)
    }
}

impl MssqlDatabase {
    /// Adds a data or log file named after the database, in the server's default
    /// folder for it (`folders` = (data, log)).
    pub fn add_file(&mut self, db_name: &str, log: bool, folders: (&str, &str)) {
        let base = if db_name.trim().is_empty() { "database" } else { db_name.trim() };
        let same_kind = self.files.iter().filter(|f| f.log == log).count();
        let suffix = if same_kind == 0 { String::new() } else { format!("_{}", same_kind + 1) };
        let (name, ext, path) = match (log, same_kind) {
            (true, _) => (format!("{}_log{}", base, suffix), "ldf", folders.1),
            (false, 0) => (base.to_string(), "mdf", folders.0),
            (false, _) => (format!("{}{}", base, suffix), "ndf", folders.0),
        };
        let file_name = format!("{}.{}", name, ext);
        self.files.push(DbFile { name, log, path: path.to_string(), file_name, ..Default::default() });
    }

    /// The value chosen for SET option `key`; blank when left to the server.
    pub fn setting(&self, key: &str) -> &str {
        self.settings.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v.as_str())
    }

    /// Chooses `value` for `key`; blank goes back to the server's default.
    pub fn set_setting(&mut self, key: &str, value: &str) {
        self.settings.retain(|(k, _)| k != key);
        if !value.is_empty() {
            self.settings.push((key.to_string(), value.to_string()));
        }
    }
}

impl PgDatabase {
    /// Installs `ext` when it isn't chosen yet, else takes it back off the list.
    pub fn toggle_extension(&mut self, ext: &Extension) {
        match self.extensions.iter().position(|e| e.name == ext.name) {
            Some(at) => {
                self.extensions.remove(at);
            }
            None => self.extensions.push(ext.clone()),
        }
    }
}

/// A collation and the character set it belongs to (MySQL; blank elsewhere).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbCollation {
    pub name: String,
    pub charset: String,
}

/// What the server offers in the New Database window. Lists a server doesn't have
/// stay empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbChoices {
    /// Roles (PostgreSQL) or logins (SQL Server) that can own the database.
    pub owners: Vec<String>,
    pub templates: Vec<String>,
    pub encodings: Vec<String>,
    pub tablespaces: Vec<String>,
    pub extensions: Vec<Extension>,
    pub charsets: Vec<String>,
    pub collations: Vec<DbCollation>,
    /// Newest first.
    pub compat_levels: Vec<String>,
    /// SQL Server's default folders for data and log files.
    pub data_path: String,
    pub log_path: String,
}

impl DbChoices {
    /// Collations of `charset`; all of them when it is blank.
    pub fn collations_for<'a>(&'a self, charset: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        let cs = charset.trim();
        self.collations.iter().filter(move |c| cs.is_empty() || c.charset.eq_ignore_ascii_case(cs)).map(|c| c.name.as_str())
    }

    /// Extensions not in `installed`.
    pub fn available_extensions<'a>(&'a self, installed: &'a [Extension]) -> impl Iterator<Item = &'a Extension> + 'a {
        self.extensions.iter().filter(move |e| !installed.iter().any(|i| i.name == e.name))
    }
}

#[cfg(test)]
mod tests {
    use super::{DbChoices, DbCollation, DbFile, Extension, MssqlDatabase, PgDatabase};

    #[test]
    fn files_are_named_after_the_database() {
        let mut m = MssqlDatabase::default();
        m.add_file("shop", false, ("D:\\data", "L:\\log\\"));
        m.add_file("shop", true, ("D:\\data", "L:\\log\\"));
        m.add_file("shop", false, ("D:\\data", "L:\\log\\"));
        let names: Vec<_> = m.files.iter().map(|f| (f.name.as_str(), f.full_path())).collect();
        assert_eq!(names, [("shop", "D:\\data\\shop.mdf".to_string()), ("shop_log", "L:\\log\\shop_log.ldf".into()), ("shop_2", "D:\\data\\shop_2.ndf".into())]);
        let linux = DbFile { path: "/var/opt/mssql/data".into(), file_name: "a.mdf".into(), ..Default::default() };
        assert_eq!((linux.full_path(), linux.group()), ("/var/opt/mssql/data/a.mdf".to_string(), "PRIMARY"));
    }

    #[test]
    fn settings_and_extensions_toggle() {
        let mut m = MssqlDatabase::default();
        m.set_setting("AUTO_CLOSE", "OFF");
        m.set_setting("AUTO_CLOSE", "ON");
        assert_eq!((m.setting("AUTO_CLOSE"), m.settings.len()), ("ON", 1));
        m.set_setting("AUTO_CLOSE", "");
        assert!(m.settings.is_empty());
        let mut pg = PgDatabase::default();
        let ext = Extension { name: "citext".into(), version: "1.6".into(), ..Default::default() };
        pg.toggle_extension(&ext);
        let choices = DbChoices { extensions: vec![ext.clone(), Extension { name: "hstore".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(choices.available_extensions(&pg.extensions).map(|e| e.name.as_str()).collect::<Vec<_>>(), ["hstore"]);
        pg.toggle_extension(&ext);
        assert!(pg.extensions.is_empty());
    }

    #[test]
    fn collations_follow_the_charset() {
        let c = |name: &str, charset: &str| DbCollation { name: name.into(), charset: charset.into() };
        let choices = DbChoices { collations: vec![c("latin1_swedish_ci", "latin1"), c("utf8mb4_bin", "utf8mb4")], ..Default::default() };
        assert_eq!(choices.collations_for("UTF8MB4").collect::<Vec<_>>(), ["utf8mb4_bin"]);
        assert_eq!(choices.collations_for("").count(), 2);
    }
}
