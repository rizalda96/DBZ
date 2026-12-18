//! Settings and connections saved in the data folder (`shared::data_dir`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::{AiConfig, ConnConfig};
use crate::shared::{data_dir, fmt_time, sanitize};
use crate::ui::theme::ThemePref;

use super::recording::RestoreEntry;
use super::recovery::RecoveryEntry;
use super::state::SavedFile;

const SETTINGS_FILE: &str = "settings.json";
const CONNECTIONS_FILE: &str = "connections.json";
const RECOVERY_FILE: &str = "recovery.json";
const MONITOR_RESTORE_FILE: &str = "monitor_restore.json";
const PREVIEW_CHARS: usize = 1200;

/// Settings saved in `settings.json` next to `connections.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemePref,
    #[serde(default)]
    pub ai: AiConfig,
}

impl Settings {
    /// Test helper for screenshots: DBZ_THEME=light|dark picks the theme.
    pub fn from_env() -> Self {
        let theme = serde_json::from_value(serde_json::Value::String(std::env::var("DBZ_THEME").unwrap_or_default())).unwrap_or(ThemePref::Light);
        Settings { theme, ..Default::default() }
    }
}

/// The app's folder. When disabled (screenshot runs) nothing is read or written.
pub struct Store {
    dir: PathBuf,
    enabled: bool,
}

impl Store {
    pub fn new(enabled: bool) -> Self {
        Store { dir: data_dir(), enabled }
    }

    pub fn load_settings(&self) -> Settings {
        self.read_json(SETTINGS_FILE).unwrap_or_default()
    }

    pub fn load_connections(&self) -> Vec<ConnConfig> {
        self.read_json::<Vec<serde_json::Value>>(CONNECTIONS_FILE).map(known_connections).unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        self.write_json(SETTINGS_FILE, s)
    }

    /// Saves connections; passwords are dropped unless "Save password" is ticked.
    pub fn save_connections(&self, cfgs: &[ConnConfig]) -> Result<(), String> {
        let stored: Vec<ConnConfig> = cfgs.iter().map(ConnConfig::for_storage).collect();
        self.write_json(CONNECTIONS_FILE, &stored)
    }

    /// The unsaved queries the last run left behind.
    pub fn load_recovery(&self) -> Vec<RecoveryEntry> {
        self.read_json(RECOVERY_FILE).unwrap_or_default()
    }

    /// Replaces the recovery file (through a temporary file, so a crash mid-write
    /// leaves the old one); with no entries it is removed.
    pub fn save_recovery(&self, entries: &[RecoveryEntry]) -> Result<(), String> {
        self.replace_json(RECOVERY_FILE, entries)
    }

    /// How to put back the servers the Server Monitor records, kept until Stop has run.
    pub fn load_monitor_restore(&self) -> Vec<RestoreEntry> {
        self.read_json(MONITOR_RESTORE_FILE).unwrap_or_default()
    }

    pub fn save_monitor_restore(&self, entries: &[RestoreEntry]) -> Result<(), String> {
        self.replace_json(MONITOR_RESTORE_FILE, entries)
    }

    /// Replaces file `name` through a temporary file, so a crash mid-write leaves the old
    /// one; with no entries it is removed.
    fn replace_json<T: Serialize>(&self, name: &str, entries: &[T]) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let path = self.dir.join(name);
        let fail = |e: std::io::Error| format!("Could not save {}: {}", name, e);
        if entries.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(e)),
                _ => Ok(()),
            };
        }
        let text = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, &path)).map_err(fail)
    }

    fn read_json<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        if !self.enabled {
            return None;
        }
        let text = std::fs::read_to_string(self.dir.join(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join(name), text)).map_err(|e| format!("Could not save {}: {}", name, e))
    }

    /// `<data>/<kind>/<connection>/<db>`, e.g. the saved queries of a database.
    pub fn folder(&self, kind: &str, cid: u64, db: &str) -> PathBuf {
        self.dir.join(kind).join(cid.to_string()).join(sanitize(db))
    }

    /// The `.sql` files in `dir`, sorted by name. `preview` reads the start of each.
    pub fn list_sql_files(dir: &Path, preview: bool) -> Vec<SavedFile> {
        let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
        let mut files: Vec<SavedFile> = rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "sql")).map(|e| saved_file(&e, preview)).collect();
        files.sort();
        files
    }
}

/// Saved connections this version can read. Entries of a kind that no longer exists
/// (the removed built-in "Sample" database) are skipped one by one, so they don't take
/// the user's other connections down with them.
fn known_connections(entries: Vec<serde_json::Value>) -> Vec<ConnConfig> {
    entries.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

fn saved_file(e: &std::fs::DirEntry, preview: bool) -> SavedFile {
    let path = e.path();
    let meta = e.metadata().ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| fmt_time(d.as_secs() as i64))
        .unwrap_or_default();
    let preview = if preview { std::fs::read_to_string(&path).map(|t| t.chars().take(PREVIEW_CHARS).collect()).unwrap_or_default() } else { String::new() };
    SavedFile { name: path.file_stem().unwrap_or_default().to_string_lossy().to_string(), size: meta.map(|m| m.len()).unwrap_or(0), modified, path, preview }
}

#[cfg(test)]
mod tests {
    use super::{known_connections, RecoveryEntry, Store, RECOVERY_FILE};
    use crate::domain::DbKind;

    #[test]
    fn recovery_file_round_trips_and_goes_away_when_empty() {
        let dir = std::env::temp_dir().join(format!("dbz_recovery_test_{}", std::process::id()));
        let store = Store { dir: dir.clone(), enabled: true };
        let e = RecoveryEntry { title: "Untitled".into(), saved_name: None, cid: 3, conn: "local".into(), kind: DbKind::PostgreSql, db: "postgres".into(), schema: "public".into(), sql: "select 1".into() };
        store.save_recovery(std::slice::from_ref(&e)).expect("saved");
        assert_eq!(store.load_recovery(), vec![e]);
        store.save_recovery(&[]).expect("removed");
        assert!(!dir.join(RECOVERY_FILE).exists() && store.load_recovery().is_empty());
        // Removing a file that is already gone is fine.
        store.save_recovery(&[]).expect("nothing to remove");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_sample_entries_are_skipped_and_the_rest_kept() {
        let saved = r#"[
            {"id": 1, "name": "Sample Data", "kind": "Sample", "host": "built-in", "port": 0, "user": "sample"},
            {"id": 2, "name": "Local", "kind": "PostgreSql", "host": "localhost", "port": 5432, "user": "postgres"}
        ]"#;
        let cfgs = known_connections(serde_json::from_str(saved).expect("valid JSON"));
        assert_eq!(cfgs.iter().map(|c| (c.id, c.name.as_str())).collect::<Vec<_>>(), [(2, "Local")]);
    }
}
