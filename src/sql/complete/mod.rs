//! Suggestions while typing SQL: snippets, keywords, tables, views, functions and the
//! columns of the tables the statement names, ranked by what fits where the cursor is.
//! Pure text work; the editor shows the list and the app loads columns.

mod context;
mod snippets;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use context::{previous_token, references, statement_around, TableRef};
use snippets::{BUILTIN_FUNCTIONS, SNIPPETS};

use super::keywords::KEYWORDS;
use super::dialect::SqlTemplates;
use crate::domain::{RoutineInfo, TableInfo};

/// Most suggestions shown at once.
const MAX_ITEMS: usize = 60;
/// Where the cursor jumps after an insert; removed from the text.
const CURSOR_MARK: &str = "$0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Column,
    Table,
    View,
    Function,
    Snippet,
    Keyword,
}

impl ItemKind {
    /// A short tag the list shows before the name.
    pub fn tag(self) -> &'static str {
        match self {
            ItemKind::Column => "col",
            ItemKind::Table => "table",
            ItemKind::View => "view",
            ItemKind::Function => "fn",
            ItemKind::Snippet => "snip",
            ItemKind::Keyword => "key",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub label: String,
    /// Replaces the typed word; `$0` marks where the cursor goes.
    pub insert: String,
    pub kind: ItemKind,
    /// Shown dimmed: what a snippet writes, a function's result, a column's table.
    pub detail: String,
}

/// What the editor knows about the database it works on.
#[derive(Default)]
pub struct Catalog<'a> {
    pub tables: &'a [TableInfo],
    pub routines: &'a [RoutineInfo],
    /// Column names of the tables loaded so far, by table name.
    pub columns: Option<&'a HashMap<String, Vec<String>>>,
    /// The server's New View / New Function scripts, offered as `cv` / `cf`.
    pub templates: Option<&'a SqlTemplates>,
}

/// The word being typed: its first char index, the text so far, and the name before
/// a dot (`u.` or `public.`).
#[derive(Debug, PartialEq)]
pub struct Typed {
    pub start: usize,
    pub prefix: String,
    pub qualifier: Option<String>,
}

pub struct Suggestions {
    pub items: Vec<Completion>,
    /// Tables whose columns would be offered but are not loaded yet.
    pub missing: Vec<String>,
}

/// The word before `cursor` (char index); None in a string or comment, and with
/// nothing typed unless `force`.
pub fn typed_at(text: &str, cursor: usize, force: bool) -> Option<Typed> {
    context::typed_at(text, cursor, force)
}

/// Where the cursor is, which kinds come first.
#[derive(Clone, Copy)]
enum Place {
    /// Start of a statement: snippets and keywords.
    Start,
    /// After FROM, JOIN, INTO…: tables and views.
    Objects,
    /// Anywhere else: columns and functions.
    Expression,
}

impl Place {
    fn rank(self, kind: ItemKind) -> usize {
        let order: [ItemKind; 6] = match self {
            Place::Start => [ItemKind::Snippet, ItemKind::Keyword, ItemKind::Table, ItemKind::View, ItemKind::Function, ItemKind::Column],
            Place::Objects => [ItemKind::Table, ItemKind::View, ItemKind::Function, ItemKind::Column, ItemKind::Keyword, ItemKind::Snippet],
            Place::Expression => [ItemKind::Column, ItemKind::Function, ItemKind::Keyword, ItemKind::Table, ItemKind::View, ItemKind::Snippet],
        };
        order.iter().position(|k| *k == kind).unwrap_or(order.len())
    }
}

/// The suggestions for `typed` in `text`.
pub fn complete(text: &str, typed: &Typed, cat: &Catalog) -> Suggestions {
    let statement = statement_around(text, typed.start);
    let refs = references(&statement);
    let mut found = Found { prefix: typed.prefix.to_lowercase(), items: Vec::new(), missing: Vec::new(), exact: false };
    let place = match &typed.qualifier {
        Some(q) => {
            qualified(q, &refs, cat, &mut found);
            Place::Expression
        }
        None => {
            everything(&refs, cat, &mut found);
            match previous_token(text, typed.start).as_str() {
                "" | ";" => Place::Start,
                "FROM" | "JOIN" | "UPDATE" | "INTO" | "TABLE" | "VIEW" => Place::Objects,
                _ => Place::Expression,
            }
        }
    };
    found.finish(place)
}

/// After `q.`: the columns of the table `q` names (or aliases), or the tables of schema `q`.
fn qualified(q: &str, refs: &[TableRef], cat: &Catalog, found: &mut Found) {
    let named = refs.iter().find(|r| r.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(q)) || same_table(&r.table, q)).map(|r| r.table.as_str());
    if let Some(table) = find_table(cat, named.unwrap_or(q)) {
        found.columns(cat, &table.name);
    }
    for t in cat.tables.iter().filter(|t| t.schema.eq_ignore_ascii_case(q)) {
        found.push(base_name(&t.name), base_name(&t.name).to_string(), object_kind(t), &t.schema);
    }
}

fn everything(refs: &[TableRef], cat: &Catalog, found: &mut Found) {
    for r in refs {
        if let Some(t) = find_table(cat, &r.table) {
            found.columns(cat, &t.name);
        }
    }
    for t in cat.tables {
        found.push(&t.name, t.name.clone(), object_kind(t), &t.comment);
    }
    for r in cat.routines {
        found.push(&r.name, format!("{}({})", r.name, CURSOR_MARK), ItemKind::Function, &r.returns);
    }
    for f in BUILTIN_FUNCTIONS {
        found.push(f, format!("{}({})", f, CURSOR_MARK), ItemKind::Function, "built-in");
    }
    for (abbr, text, what) in SNIPPETS {
        found.push(abbr, text.to_string(), ItemKind::Snippet, what);
    }
    if let Some(t) = cat.templates {
        found.push("cv", t.new_view.to_string(), ItemKind::Snippet, "CREATE VIEW …");
        found.push("cf", t.new_function.to_string(), ItemKind::Snippet, "CREATE FUNCTION …");
    }
    for k in KEYWORDS {
        found.push(k, k.to_string(), ItemKind::Keyword, "");
    }
}

fn object_kind(t: &TableInfo) -> ItemKind {
    if t.is_view {
        ItemKind::View
    } else {
        ItemKind::Table
    }
}

/// The part after the schema: "orders" for "sales.orders".
fn base_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn same_table(written: &str, name: &str) -> bool {
    written.eq_ignore_ascii_case(name) || base_name(written).eq_ignore_ascii_case(name)
}

/// The listed table `written` refers to: by its full name, else by the part after the schema.
fn find_table<'a>(cat: &'a Catalog, written: &str) -> Option<&'a TableInfo> {
    let exact = cat.tables.iter().find(|t| t.name.eq_ignore_ascii_case(written));
    exact.or_else(|| cat.tables.iter().find(|t| base_name(&t.name).eq_ignore_ascii_case(base_name(written))))
}

/// Candidates that match the typed text, with how well they match.
struct Found {
    prefix: String,
    items: Vec<(usize, Completion)>,
    missing: Vec<String>,
    /// The typed word already is a whole name or keyword: only longer names starting
    /// with it are still offered, so Enter after `users` still breaks the line.
    exact: bool,
}

impl Found {
    /// Keeps `label` when it starts with the typed text, or (names only) contains it;
    /// skips one that would put back exactly what is typed.
    fn push(&mut self, label: &str, insert: String, kind: ItemKind, detail: &str) {
        if insert.to_lowercase() == self.prefix {
            self.exact = true;
            return;
        }
        let lower = label.to_lowercase();
        let score = if lower.starts_with(&self.prefix) {
            0
        } else if !matches!(kind, ItemKind::Keyword | ItemKind::Snippet) && lower.contains(&self.prefix) {
            1
        } else {
            return;
        };
        self.items.push((score, Completion { label: label.to_string(), insert, kind, detail: detail.to_string() }));
    }

    fn columns(&mut self, cat: &Catalog, table: &str) {
        match cat.columns.and_then(|c| c.get(table)) {
            Some(cols) => {
                for c in cols {
                    self.push(c, c.clone(), ItemKind::Column, table);
                }
            }
            None if !self.missing.iter().any(|m| m == table) => self.missing.push(table.to_string()),
            None => {}
        }
    }

    fn finish(mut self, place: Place) -> Suggestions {
        self.items.sort_by(|(sa, a), (sb, b)| (sa, place.rank(a.kind), a.label.to_lowercase()).cmp(&(sb, place.rank(b.kind), b.label.to_lowercase())));
        self.items.dedup_by(|(_, a), (_, b)| a.kind == b.kind && a.label == b.label);
        if self.exact {
            // Only longer names that start with it (add → add_numbers) stay; "contains"
            // matches would turn Enter after a finished word into an insert.
            self.items.retain(|(score, _)| *score == 0);
        }
        let items = self.items.into_iter().take(MAX_ITEMS).map(|(_, c)| c).collect();
        Suggestions { items, missing: self.missing }
    }
}

/// Puts `insert` in place of chars `start..end` of `text`; returns the char index the
/// cursor goes to (`$0`, or the end of the insert).
pub fn insert_completion(text: &mut String, (start, end): (usize, usize), insert: &str) -> usize {
    let byte = |i: usize| text.char_indices().nth(i).map_or(text.len(), |(b, _)| b);
    let (from, to) = (byte(start), byte(end.max(start)));
    let (before, after) = insert.split_once(CURSOR_MARK).unwrap_or((insert, ""));
    text.replace_range(from..to, &format!("{}{}", before, after));
    start + before.chars().count()
}
