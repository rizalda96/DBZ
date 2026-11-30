//! The visual filter as a WHERE condition. Values go in as string literals, which every
//! server compares with any column type; text matches cast the column to text first.

use super::Dialect;
use crate::domain::{Condition, Filter, FilterEntry, FilterNode, FilterOp, Joiner};

/// The WHERE condition (without `WHERE`) of the ticked, complete entries; empty when none apply.
pub fn filter_sql(d: &dyn Dialect, f: &Filter) -> String {
    entries_sql(d, &f.entries).unwrap_or_default()
}

fn entries_sql(d: &dyn Dialect, entries: &[FilterEntry]) -> Option<String> {
    let mut out = String::new();
    for e in entries.iter().filter(|e| e.enabled) {
        let Some(sql) = node_sql(d, &e.node) else { continue };
        if !out.is_empty() {
            out.push_str(if e.joiner == Joiner::Or { " OR " } else { " AND " });
        }
        out.push_str(&sql);
    }
    (!out.is_empty()).then_some(out)
}

fn node_sql(d: &dyn Dialect, node: &FilterNode) -> Option<String> {
    match node {
        FilterNode::Cond(c) => condition_sql(d, c),
        FilterNode::Group(items) => entries_sql(d, items).map(|s| format!("({})", s)),
    }
}

fn condition_sql(d: &dyn Dialect, c: &Condition) -> Option<String> {
    if !c.is_complete() {
        return None;
    }
    if c.op == FilterOp::Custom {
        let custom = c.values[0].trim();
        return (!custom.is_empty()).then(|| format!("({})", custom));
    }
    let col = d.quote_ident(&c.column);
    let v = |i: usize| d.str_literal(&c.values[i]);
    let list = || c.values.iter().map(|s| d.str_literal(s)).collect::<Vec<_>>().join(", ");
    Some(match c.op {
        FilterOp::Eq | FilterOp::Ne | FilterOp::Lt | FilterOp::Le | FilterOp::Gt | FilterOp::Ge => format!("{} {} {}", col, compare_symbol(c.op), v(0)),
        FilterOp::IsNull => format!("{} IS NULL", col),
        FilterOp::IsNotNull => format!("{} IS NOT NULL", col),
        FilterOp::IsEmpty => format!("{} = ''", d.as_text(&col)),
        FilterOp::IsNotEmpty => format!("{} <> ''", d.as_text(&col)),
        FilterOp::Between => format!("{} BETWEEN {} AND {}", col, v(0), v(1)),
        FilterOp::NotBetween => format!("{} NOT BETWEEN {} AND {}", col, v(0), v(1)),
        FilterOp::InList => format!("{} IN ({})", col, list()),
        FilterOp::NotInList => format!("{} NOT IN ({})", col, list()),
        _ => text_match(d, &col, c),
    })
}

/// `!=` is written `<>`, which every server accepts.
fn compare_symbol(op: FilterOp) -> &'static str {
    match op {
        FilterOp::Ne => "<>",
        FilterOp::Lt => "<",
        FilterOp::Le => "<=",
        FilterOp::Gt => ">",
        FilterOp::Ge => ">=",
        _ => "=",
    }
}

/// contains / begins with / ends with and their negations, as LIKE with `!` as escape.
fn text_match(d: &dyn Dialect, col: &str, c: &Condition) -> String {
    let value = like_escape(&c.values[0]);
    let (pattern, case_sensitive, negated) = match c.op {
        FilterOp::ContainsCi => (format!("%{}%", value), false, false),
        FilterOp::NotContains => (format!("%{}%", value), true, true),
        FilterOp::NotContainsCi => (format!("%{}%", value), false, true),
        FilterOp::BeginsWith => (format!("{}%", value), true, false),
        FilterOp::NotBeginsWith => (format!("{}%", value), true, true),
        FilterOp::EndsWith => (format!("%{}", value), true, false),
        FilterOp::NotEndsWith => (format!("%{}", value), true, true),
        _ => (format!("%{}%", value), true, false),
    };
    let text = d.as_text(col);
    let pattern = d.str_literal(&pattern);
    let like = if case_sensitive { d.like(&text, &pattern) } else { d.ilike(&text, &pattern) };
    if negated {
        format!("NOT ({} ESCAPE '!')", like)
    } else {
        format!("{} ESCAPE '!'", like)
    }
}

/// `s` with the LIKE wildcards (and `[`, a wildcard on SQL Server) taken literally.
fn like_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '!' | '%' | '_' | '[') {
            out.push('!');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::filter_sql;
    use crate::domain::{Condition, Filter, FilterEntry, FilterNode, FilterOp, Joiner};
    use crate::sql::{MySqlDialect, PgDialect};

    fn cond(col: &str, op: FilterOp, values: &[&str]) -> FilterEntry {
        FilterEntry::new(FilterNode::Cond(Condition { column: col.into(), op, values: values.iter().map(|v| v.to_string()).collect() }))
    }

    #[test]
    fn joins_conditions_and_groups() {
        let mut or = cond("name", FilterOp::ContainsCi, &["a_b"]);
        or.joiner = Joiner::Or;
        let group = FilterEntry::new(FilterNode::Group(vec![cond("age", FilterOp::Gt, &["30"]), or]));
        let f = Filter { entries: vec![cond("id", FilterOp::Eq, &["7"]), group] };
        assert_eq!(filter_sql(&PgDialect, &f), "\"id\" = '7' AND (\"age\" > '30' OR CAST(\"name\" AS text) ILIKE '%a!_b%' ESCAPE '!')");
    }

    #[test]
    fn unticked_and_unfinished_entries_are_left_out() {
        let mut off = cond("a", FilterOp::Eq, &["1"]);
        off.enabled = false;
        let f = Filter { entries: vec![off, cond("b", FilterOp::Eq, &[]), FilterEntry::new(FilterNode::Group(vec![]))] };
        assert_eq!(filter_sql(&PgDialect, &f), "");
    }

    #[test]
    fn lists_ranges_nulls_and_custom() {
        let f = Filter {
            entries: vec![
                cond("a", FilterOp::NotInList, &["x", "y"]),
                cond("b", FilterOp::Between, &["1", "5"]),
                cond("c", FilterOp::IsNull, &[]),
                cond("", FilterOp::Custom, &["d > 2"]),
                cond("e", FilterOp::NotBeginsWith, &["50%"]),
            ],
        };
        let sql = filter_sql(&MySqlDialect, &f);
        assert_eq!(sql, "`a` NOT IN ('x', 'y') AND `b` BETWEEN '1' AND '5' AND `c` IS NULL AND (d > 2) AND NOT (CAST(CAST(`e` AS CHAR) AS BINARY) LIKE '50!%%' ESCAPE '!')");
    }
}
