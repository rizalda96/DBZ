//! Splitting a script into statements.

/// What a server's scripts may contain besides quotes and `--` / `/* */` comments.
#[derive(Clone, Copy)]
pub(super) struct SplitRules {
    /// `#` starts a comment to the end of the line (MySQL). On PostgreSQL `#` is an
    /// operator (`#>>`, `#-`).
    pub hash_comments: bool,
    /// `$$ … $$` and `$tag$ … $tag$` bodies (PostgreSQL functions, DO blocks).
    pub dollar_quotes: bool,
}

pub(super) const MYSQL_RULES: SplitRules = SplitRules { hash_comments: true, dollar_quotes: false };
pub(super) const PG_RULES: SplitRules = SplitRules { hash_comments: false, dollar_quotes: true };

/// Split a script into statements on `;`, respecting quotes and comments (MySQL rules).
pub fn split_statements(sql: &str) -> Vec<String> {
    split_with(sql, MYSQL_RULES)
}

/// Split a script into statements on `;` under `rules`.
pub(super) fn split_with(sql: &str, rules: SplitRules) -> Vec<String> {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            i = quoted_char(&chars, i, q, &mut cur, &mut quote);
            continue;
        }
        if let Some(end) = rules.dollar_quotes.then(|| dollar_quoted(&chars, i)).flatten() {
            cur.extend(&chars[i..end]);
            i = end;
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '-' if chars.get(i + 1) == Some(&'-') => i = skip_line(&chars, i, &mut cur),
            '#' if rules.hash_comments => i = skip_line(&chars, i, &mut cur),
            '/' if chars.get(i + 1) == Some(&'*') => i = skip_block(&chars, i),
            ';' => push_statement(&mut out, &mut cur),
            _ => cur.push(c),
        }
        i += 1;
    }
    push_statement(&mut out, &mut cur);
    out
}

/// When a dollar quote (`$$` or `$tag$`) opens at `i`: the index just past its closing
/// tag, or the end of the script when it never closes.
fn dollar_quoted(chars: &[char], i: usize) -> Option<usize> {
    if chars[i] != '$' {
        return None;
    }
    // `a$b$` is a name and `$1` a parameter, not a quote.
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    if i > 0 && ident(chars[i - 1]) {
        return None;
    }
    let tag_len = chars[i + 1..].iter().take_while(|c| c.is_alphanumeric() || **c == '_').count();
    let close = i + 1 + tag_len;
    if chars.get(close) != Some(&'$') || chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let tag = &chars[i..=close];
    let body = close + 1;
    let end = (body..chars.len()).find(|&j| chars[j..].starts_with(tag)).map_or(chars.len(), |j| j + tag.len());
    Some(end)
}

/// Handles one character inside a quoted run; returns the next index.
fn quoted_char(chars: &[char], i: usize, q: char, cur: &mut String, quote: &mut Option<char>) -> usize {
    let c = chars[i];
    cur.push(c);
    if c == '\\' && q != '"' && i + 1 < chars.len() {
        cur.push(chars[i + 1]);
        return i + 2;
    }
    if c == q {
        *quote = None;
    }
    i + 1
}

/// Skips a `--` or `#` comment; returns the index of the line break (or the end).
fn skip_line(chars: &[char], mut i: usize, cur: &mut String) -> usize {
    while i < chars.len() && chars[i] != '\n' {
        i += 1;
    }
    cur.push('\n');
    i
}

/// Skips a `/* */` comment; returns the index of its closing `/`.
fn skip_block(chars: &[char], mut i: usize) -> usize {
    i += 2;
    while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
        i += 1;
    }
    i + 1
}

fn push_statement(out: &mut Vec<String>, cur: &mut String) {
    let s = cur.trim();
    if !s.is_empty() {
        out.push(s.to_string());
    }
    cur.clear();
}

#[cfg(test)]
mod tests {
    use super::{split_with, MYSQL_RULES, PG_RULES};

    const FUNCTION: &str = "CREATE OR REPLACE FUNCTION public.insert_data_pooling()\n RETURNS trigger\n LANGUAGE plpgsql\nAS $function$\nDECLARE\n  tableName text := TG_TABLE_NAME;\n  -- a comment; with a semicolon\nBEGIN\n  RAISE NOTICE 'it''s %; ok', tableName;\n  RETURN NEW;\nEND;\n$function$";

    #[test]
    fn dollar_quoted_bodies_stay_whole() {
        let script = format!("{};\nSELECT 1;\nDO $$ BEGIN PERFORM 1; END $$;", FUNCTION);
        let v = split_with(&script, PG_RULES);
        assert_eq!(v, [FUNCTION, "SELECT 1", "DO $$ BEGIN PERFORM 1; END $$"]);
    }

    #[test]
    fn dollars_that_are_not_quotes() {
        let v = split_with("SELECT $1, a$b$ FROM t WHERE x = $2; SELECT data #>> '{a}' FROM t", PG_RULES);
        assert_eq!(v, ["SELECT $1, a$b$ FROM t WHERE x = $2", "SELECT data #>> '{a}' FROM t"]);
        // An unclosed body runs to the end instead of being cut.
        assert_eq!(split_with("DO $x$ BEGIN; END;", PG_RULES), ["DO $x$ BEGIN; END;"]);
    }

    #[test]
    fn mysql_keeps_hash_comments_and_ignores_dollars() {
        assert_eq!(split_with("SELECT 1; # x; y\nSELECT '$$;'", MYSQL_RULES), ["SELECT 1", "SELECT '$$;'"]);
        assert_eq!(split_with("SELECT $$; SELECT 2", MYSQL_RULES), ["SELECT $$", "SELECT 2"]);
    }
}
