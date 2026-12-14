use serde_json::Value;

use super::{open_connections, seal_with};
use crate::domain::{ConnConfig, DbKind};

/// The lowest count `open_connections` accepts, so the tests stay fast.
const FAST: u32 = 10_000;
const PASS: &str = "correct horse";

fn conn(name: &str, password: &str, save: bool) -> ConnConfig {
    ConnConfig { name: name.into(), host: "db.example.internal".into(), password: password.into(), save_password: save, ..ConnConfig::blank(1, DbKind::PostgreSql) }
}

fn sealed(conns: &[ConnConfig], pass: &str) -> Vec<u8> {
    seal_with(conns, pass, FAST).expect("seal")
}

/// The envelope with one field replaced, as bytes again.
fn with_field(bytes: &[u8], field: &str, value: Value) -> Vec<u8> {
    let mut v: Value = serde_json::from_slice(bytes).expect("envelope");
    v[field] = value;
    serde_json::to_vec(&v).expect("json")
}

fn error_of(bytes: &[u8], pass: &str) -> String {
    open_connections(bytes, pass).expect_err("should be refused").to_string()
}

#[test]
fn round_trip_keeps_only_saved_passwords() {
    let got = open_connections(&sealed(&[conn("a", "s3cret", true), conn("b", "typed", false)], PASS), PASS).expect("open");
    let names: Vec<&str> = got.iter().map(|c| c.name.as_str()).collect();
    let passwords: Vec<&str> = got.iter().map(|c| c.password.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(passwords, ["s3cret", ""]);
}

#[test]
fn sealed_file_hides_passwords_and_hosts() {
    let text = String::from_utf8_lossy(&sealed(&[conn("a", "s3cret", true)], PASS)).into_owned();
    assert!(!text.contains("s3cret"));
    assert!(!text.contains("db.example.internal"));
    assert!(text.contains("dbz-connections"));
}

#[test]
fn each_backup_has_its_own_salt_and_nonce() {
    let conns = [conn("a", "s3cret", true)];
    assert_ne!(sealed(&conns, PASS), sealed(&conns, PASS));
}

#[test]
fn wrong_passphrase_is_refused() {
    assert!(error_of(&sealed(&[conn("a", "s3cret", true)], PASS), "wrong pass").contains("Wrong passphrase"));
}

#[test]
fn tampered_data_is_refused() {
    let bytes = sealed(&[conn("a", "s3cret", true)], PASS);
    let v: Value = serde_json::from_slice(&bytes).expect("envelope");
    let data = v["data"].as_str().expect("data").to_string();
    let flipped = if data.starts_with('A') { "B" } else { "A" };
    let tampered = with_field(&bytes, "data", Value::String(format!("{}{}", flipped, &data[1..])));
    assert!(error_of(&tampered, PASS).contains("Wrong passphrase"));
}

#[test]
fn foreign_file_is_refused() {
    assert!(error_of(b"not json", PASS).contains("Not a DBZ connection backup"));
    assert!(error_of(br#"{"format":"other"}"#, PASS).contains("Not a DBZ connection backup"));
    let other = with_field(&sealed(&[], PASS), "format", Value::String("other".into()));
    assert!(error_of(&other, PASS).contains("Not a DBZ connection backup"));
}

#[test]
fn newer_version_is_refused() {
    let newer = with_field(&sealed(&[], PASS), "version", Value::from(2));
    assert!(error_of(&newer, PASS).contains("newer DBZ"));
}

#[test]
fn absurd_iterations_are_refused() {
    for n in [0u32, 9_999, 2_000_001, 100_000_000] {
        let odd = with_field(&sealed(&[], PASS), "iterations", Value::from(n));
        assert!(error_of(&odd, PASS).contains("out of range"), "iterations {}", n);
    }
}

#[test]
fn passphrase_is_used_exactly_as_typed() {
    let bytes = sealed(&[conn("a", "s3cret", true)], " pässwörd ");
    assert!(open_connections(&bytes, "pässwörd").is_err());
    assert_eq!(open_connections(&bytes, " pässwörd ").expect("open")[0].password, "s3cret");
}

#[test]
fn empty_list_round_trips() {
    assert!(open_connections(&sealed(&[], PASS), PASS).expect("open").is_empty());
}
