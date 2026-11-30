//! Reading the text around the cursor: the word being typed, the statement it sits
//! in, the word before it, and the tables that statement names.

use super::Typed;
use crate::sql::is_keyword;

/// Quotes around names; dropped, the name inside stays one word.
const QUOTES: [char; 4] = ['"', '`', '[', ']'];
/// Words after which a table name comes.
const TABLE_AFTER: [&str; 4] = ["FROM", "JOIN", "UPDATE", "INTO"];

/// A table a statement names, and its alias.
#[derive(Debug, PartialEq)]
pub(super) struct TableRef {
    pub table: String,
    pub alias: Option<String>,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The word before `cursor` (a char index). None inside a string or a `--` comment,
/// and when nothing is typed unless `force` (Ctrl+Space).
pub(super) fn typed_at(text: &str, cursor: usize, force: bool) -> Option<Typed> {
    let before: Vec<char> = text.chars().take(cursor).collect();
    if in_string_or_comment(&before) {
        return None;
    }
    let start = word_start(&before, before.len());
    let prefix: String = before[start..].iter().collect();
    let qualifier = if start > 0 && before[start - 1] == '.' { qualifier_before(&before, start - 1) } else { None };
    if prefix.is_empty() && qualifier.is_none() && !force {
        return None;
    }
    Some(Typed { start, prefix, qualifier })
}

fn word_start(chars: &[char], end: usize) -> usize {
    let mut i = end;
    while i > 0 && is_ident(chars[i - 1]) {
        i -= 1;
    }
    i
}

/// The name before the dot at `dot`, without its quotes.
fn qualifier_before(chars: &[char], dot: usize) -> Option<String> {
    let quoted = dot > 0 && QUOTES.contains(&chars[dot - 1]);
    let end = if quoted { dot - 1 } else { dot };
    let start = if quoted { chars[..end].iter().rposition(|c| QUOTES.contains(c)).map(|p| p + 1)? } else { word_start(chars, end) };
    let name: String = chars[start..end].iter().collect();
    (!name.is_empty()).then_some(name)
}

/// Inside a '…' string, or after `--` on the cursor's line.
fn in_string_or_comment(before: &[char]) -> bool {
    let quotes = before.iter().filter(|c| **c == '\'').count();
    let line_start = before.iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1);
    let line: String = before[line_start..].iter().collect();
    quotes % 2 == 1 || line.contains("--")
}

/// The statement around char `at`: from the `;` before it to the `;` after it.
pub(super) fn statement_around(text: &str, at: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = at.min(chars.len());
    let start = chars[..at].iter().rposition(|c| *c == ';').map_or(0, |p| p + 1);
    let end = chars[at..].iter().position(|c| *c == ';').map_or(chars.len(), |p| at + p);
    chars[start..end].iter().collect()
}

/// The word before char `at` in upper case, or the punctuation there ("," "(" ";");
/// empty at the start of the text.
pub(super) fn previous_token(text: &str, at: usize) -> String {
    let before: Vec<char> = text.chars().take(at).collect();
    let mut end = before.len();
    while end > 0 && before[end - 1].is_whitespace() {
        end -= 1;
    }
    match before.get(end.wrapping_sub(1)) {
        None => String::new(),
        Some(c) if is_ident(*c) => before[word_start(&before, end)..end].iter().collect::<String>().to_uppercase(),
        Some(c) => c.to_string(),
    }
}

/// Words and the punctuation that ends a table list; quotes are dropped.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if is_ident(c) || c == '.' {
            cur.push(c);
            continue;
        }
        if QUOTES.contains(&c) {
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if matches!(c, ',' | '(' | ')') {
            out.push(c.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_name(t: &str) -> bool {
    t.chars().next().is_some_and(is_ident) && !is_keyword(t)
}

/// The tables after FROM, JOIN, UPDATE and INTO, with their aliases.
pub(super) fn references(statement: &str) -> Vec<TableRef> {
    let toks = tokens(statement);
    let mut refs = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if TABLE_AFTER.contains(&toks[i].to_uppercase().as_str()) {
            i = table_list(&toks, i + 1, &mut refs);
        } else {
            i += 1;
        }
    }
    refs
}

/// `name [AS] [alias] [, …]` from token `i`; returns where it stopped.
fn table_list(toks: &[String], mut i: usize, refs: &mut Vec<TableRef>) -> usize {
    while let Some(table) = toks.get(i).filter(|t| is_name(t)) {
        i += 1;
        if toks.get(i).is_some_and(|t| t.eq_ignore_ascii_case("AS")) {
            i += 1;
        }
        let alias = toks.get(i).filter(|t| is_name(t)).cloned();
        if alias.is_some() {
            i += 1;
        }
        refs.push(TableRef { table: table.clone(), alias });
        if toks.get(i).map(String::as_str) != Some(",") {
            return i;
        }
        i += 1;
    }
    i
}
