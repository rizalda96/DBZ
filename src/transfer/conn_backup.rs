//! Backups of DBZ's own connections, saved passwords included, in one file locked by a
//! passphrase: PBKDF2-HMAC-SHA256 makes the key, AES-256-GCM seals the list, and a
//! small JSON envelope carries what opening it needs.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};

use super::write_file;
use crate::db::DbError;
use crate::domain::ConnConfig;

/// What the file picker offers for a backup.
pub const BACKUP_EXTENSION: &str = "dbzconn";
/// The shortest passphrase a backup accepts, in characters.
pub const MIN_PASSPHRASE: usize = 8;

const FORMAT: &str = "dbz-connections";
const VERSION: u32 = 1;
const KDF: &str = "pbkdf2-sha256";
/// OWASP's count for PBKDF2-HMAC-SHA256.
const ITERATIONS: u32 = 600_000;
/// What a file may ask for: fewer is too weak to be ours, and more would freeze the
/// window (the key is derived on the UI thread) for a file DBZ didn't write.
const ACCEPTED_ITERATIONS: std::ops::RangeInclusive<u32> = 10_000..=2_000_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

const NOT_OURS: &str = "Not a DBZ connection backup.";
const WRONG_PASS: &str = "Wrong passphrase, or the file is damaged.";

#[derive(Serialize, Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    data: String,
}

/// Writes `conns` as they are stored (a password only where "Save password" is on) to
/// `path`, sealed with `passphrase`.
pub fn write_backup(path: &str, conns: &[ConnConfig], passphrase: &str) -> Result<(), DbError> {
    write_file(path, seal_with(conns, passphrase, ITERATIONS)?)
}

/// The connections in the backup at `path`, made by [`write_backup`].
pub fn read_backup(path: &str, passphrase: &str) -> Result<Vec<ConnConfig>, DbError> {
    let bytes = std::fs::read(path).map_err(|e| DbError::Io(format!("Could not read {}: {}", path, e)))?;
    open_connections(&bytes, passphrase)
}

fn seal_with(conns: &[ConnConfig], passphrase: &str, iterations: u32) -> Result<Vec<u8>, DbError> {
    let stored: Vec<ConnConfig> = conns.iter().map(ConnConfig::for_storage).collect();
    let plain = serde_json::to_vec(&stored).map_err(|e| DbError::Invalid(format!("Could not write the connections: {}", e)))?;
    let (mut salt, mut nonce) = ([0u8; SALT_LEN], [0u8; NONCE_LEN]);
    getrandom::fill(&mut salt).and_then(|_| getrandom::fill(&mut nonce)).map_err(|e| DbError::Invalid(format!("No random numbers for the backup: {}", e)))?;
    let data = cipher(passphrase, &salt, iterations)
        .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
        .map_err(|_| DbError::Invalid("Could not encrypt the backup.".into()))?;
    let envelope = Envelope { format: FORMAT.into(), version: VERSION, kdf: KDF.into(), iterations, salt: STANDARD.encode(salt), nonce: STANDARD.encode(nonce), data: STANDARD.encode(data) };
    serde_json::to_vec_pretty(&envelope).map_err(|e| DbError::Invalid(format!("Could not write the backup: {}", e)))
}

fn open_connections(bytes: &[u8], passphrase: &str) -> Result<Vec<ConnConfig>, DbError> {
    let envelope = read_envelope(bytes)?;
    let salt = decode(&envelope.salt)?;
    let nonce = decode(&envelope.nonce)?;
    if nonce.len() != NONCE_LEN {
        return Err(DbError::Invalid(NOT_OURS.into()));
    }
    let data = decode(&envelope.data)?;
    let plain = cipher(passphrase, &salt, envelope.iterations).decrypt(Nonce::from_slice(&nonce), data.as_slice()).map_err(|_| DbError::Invalid(WRONG_PASS.into()))?;
    serde_json::from_slice(&plain).map_err(|_| DbError::Invalid(NOT_OURS.into()))
}

/// The envelope, checked before any key is derived.
fn read_envelope(bytes: &[u8]) -> Result<Envelope, DbError> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| DbError::Invalid(NOT_OURS.into()))?;
    if envelope.format != FORMAT || envelope.kdf != KDF {
        return Err(DbError::Invalid(NOT_OURS.into()));
    }
    if envelope.version > VERSION {
        return Err(DbError::Invalid("This backup was made by a newer DBZ; update DBZ to restore it.".into()));
    }
    if !ACCEPTED_ITERATIONS.contains(&envelope.iterations) {
        return Err(DbError::Invalid("The backup's settings are out of range; the file may be damaged.".into()));
    }
    Ok(envelope)
}

fn decode(text: &str) -> Result<Vec<u8>, DbError> {
    STANDARD.decode(text).map_err(|_| DbError::Invalid(NOT_OURS.into()))
}

fn cipher(passphrase: &str, salt: &[u8], iterations: u32) -> Aes256Gcm {
    let mut key = [0u8; KEY_LEN];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(passphrase.as_bytes(), salt, iterations, &mut key);
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key))
}

#[cfg(test)]
#[path = "conn_backup_tests.rs"]
mod tests;
