use std::collections::HashMap;

use super::context::{previous_token, references, statement_around, TableRef};
use super::{complete, insert_completion, typed_at, Catalog, ItemKind, Typed};
use crate::domain::{RoutineInfo, TableInfo};

fn table(name: &str, schema: &str, is_view: bool) -> TableInfo {
    TableInfo { name: name.into(), schema: schema.into(), is_view, ..Default::default() }
}

fn tables() -> Vec<TableInfo> {
    vec![table("users", "public", false), table("user_sites", "public", false), table("active_users", "public", true), table("sales.orders", "sales", false)]
}

fn labels(text: &str, cat: &Catalog) -> Vec<String> {
    let typed = typed_at(text, text.chars().count(), false).expect("a word is typed");
    complete(text, &typed, cat).items.into_iter().map(|c| c.label).collect()
}

#[test]
fn the_typed_word_and_its_qualifier() {
    assert_eq!(typed_at("SELECT u.na", 11, false), Some(Typed { start: 9, prefix: "na".into(), qualifier: Some("u".into()) }));
    assert_eq!(typed_at("SELECT \"u\".", 11, false).and_then(|t| t.qualifier), Some("u".into()));
    assert_eq!(typed_at("SELECT ", 7, false), None);
    assert!(typed_at("SELECT ", 7, true).is_some());
    assert_eq!(typed_at("WHERE a = 'us", 13, false), None);
    assert_eq!(typed_at("-- us", 5, false), None);
}

#[test]
fn tables_and_aliases_of_a_statement() {
    let refs = references("SELECT * FROM users u JOIN sales.orders AS o ON o.id = u.id, roles WHERE 1");
    assert_eq!(
        refs,
        vec![
            TableRef { table: "users".into(), alias: Some("u".into()) },
            TableRef { table: "sales.orders".into(), alias: Some("o".into()) },
        ]
    );
    assert_eq!(references("UPDATE users SET a = 1")[0].table, "users");
    assert_eq!(statement_around("SELECT 1; SELECT 2; SELECT 3", 12), " SELECT 2");
    assert_eq!(previous_token("SELECT a, ", 10), ",");
    assert_eq!(previous_token("select * from ", 14), "FROM");
}

#[test]
fn after_from_tables_and_views_come_first() {
    let t = tables();
    let cat = Catalog { tables: &t, ..Default::default() };
    let got = labels("SELECT * FROM us", &cat);
    assert_eq!(&got[..2], ["user_sites", "users"]);
    assert!(got.contains(&"active_users".to_string()));
}

#[test]
fn statement_start_offers_snippets_and_keywords() {
    let got = labels("sel", &Catalog::default());
    assert_eq!(got[0], "sel");
    assert!(got.contains(&"SELECT".to_string()));
}

#[test]
fn columns_of_an_alias_and_missing_columns() {
    let t = tables();
    let mut cols = HashMap::new();
    cols.insert("users".to_string(), vec!["id".to_string(), "name".to_string()]);
    let cat = Catalog { tables: &t, columns: Some(&cols), ..Default::default() };
    let text = "SELECT u.n FROM users u";
    let typed = typed_at(text, 10, false).expect("typed");
    let s = complete(text, &typed, &cat);
    assert_eq!(s.items.iter().map(|c| (c.label.as_str(), c.kind)).collect::<Vec<_>>(), [("name", ItemKind::Column)]);
    let text = "SELECT o. FROM sales.orders o";
    let typed = typed_at(text, 9, false).expect("typed");
    assert_eq!(complete(text, &typed, &cat).missing, ["sales.orders"]);
}

#[test]
fn a_whole_name_closes_the_list() {
    let t = tables();
    let cat = Catalog { tables: &t, ..Default::default() };
    let typed = typed_at("SELECT * FROM users", 19, false).expect("typed");
    assert!(complete("SELECT * FROM users", &typed, &cat).items.is_empty());
}

#[test]
fn schema_qualifier_lists_its_tables() {
    let t = tables();
    let cat = Catalog { tables: &t, ..Default::default() };
    assert_eq!(labels("SELECT * FROM sales.", &cat), ["orders"]);
}

#[test]
fn functions_open_their_brackets() {
    let r = [RoutineInfo { name: "add_numbers".into(), returns: "integer".into(), ..Default::default() }];
    let cat = Catalog { routines: &r, ..Default::default() };
    let typed = typed_at("SELECT add", 10, false).expect("typed");
    let s = complete("SELECT add", &typed, &cat);
    assert_eq!(s.items[0].insert, "add_numbers($0)");
}

#[test]
fn inserting_replaces_the_word_and_places_the_cursor() {
    let mut text = "SELECT * FROM us WHERE é".to_string();
    let cursor = insert_completion(&mut text, (14, 16), "users");
    assert_eq!((text.as_str(), cursor), ("SELECT * FROM users WHERE é", 19));
    let mut text = "sel".to_string();
    let cursor = insert_completion(&mut text, (0, 3), "SELECT * FROM $0");
    assert_eq!((text.as_str(), cursor), ("SELECT * FROM ", 14));
}
