//! File › Backup Connections and Restore Connections: every connection, with its saved
//! password, in one file locked by a passphrase (`transfer::write_backup`).

use std::path::Path;

use super::{Dbz, Dialog};
use crate::domain::ConnConfig;
use crate::shared::{default_dir, now_string};
use crate::transfer::{read_backup, write_backup, BACKUP_EXTENSION};

const BACKUP_TITLE: &str = "Backup Connections";
const RESTORE_TITLE: &str = "Restore Connections";

impl Dbz {
    /// Opens the backup dialog with a dated file in the documents folder.
    pub(super) fn show_backup_conns(&mut self) {
        if self.ws.conns.is_empty() {
            return self.alert(BACKUP_TITLE, "There are no connections to back up.");
        }
        let date = now_string().get(..10).unwrap_or_default().to_string();
        let path = default_dir().join(format!("dbz-connections-{}.{}", date, BACKUP_EXTENSION)).to_string_lossy().to_string();
        self.dialogs.dialog = Some(Dialog::BackupConns { path, pass: String::new(), again: String::new() });
    }

    pub(super) fn backup_conns(&mut self, path: &str, passphrase: &str) {
        let cfgs: Vec<ConnConfig> = self.ws.conns.iter().map(|c| c.cfg.clone()).collect();
        if let Err(e) = write_backup(path, &cfgs, passphrase) {
            return self.alert(BACKUP_TITLE, e.to_string());
        }
        let mut msg = format!("Backed up {} connection(s) to {}.", cfgs.len(), file_name(path));
        let unsaved = cfgs.iter().filter(|c| !c.save_password).count();
        if unsaved > 0 {
            msg.push_str(&format!("\n{} without a password (\"Save password\" is off).", unsaved));
        }
        self.alert(BACKUP_TITLE, msg);
    }

    pub(super) fn restore_conns(&mut self, path: &str, passphrase: &str) {
        let conns = match read_backup(path, passphrase) {
            Ok(c) => c,
            Err(e) => return self.alert(RESTORE_TITLE, e.to_string()),
        };
        let merged = self.merge_conns(conns);
        let msg = format!("Restored {} connection(s).{}", merged.added, merged.notes());
        self.alert(RESTORE_TITLE, msg);
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}
