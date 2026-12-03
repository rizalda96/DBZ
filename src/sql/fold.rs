//! The parts of a script the editor can fold: brackets and block comments that span
//! more than one line. Brackets inside quotes and comments don't count.

use super::sql_tokens::{tokens, Kind};

/// Lines `start..=end` (from 0); folded, `start` stays visible and the rest hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldRegion {
    pub start: usize,
    pub end: usize,
}

/// Every foldable region, one per start line (the outermost), by start line.
pub fn fold_regions(sql: &str) -> Vec<FoldRegion> {
    let breaks: Vec<usize> = sql.match_indices('\n').map(|(i, _)| i).collect();
    let line_of = |byte: usize| breaks.partition_point(|&b| b < byte);
    let mut found = vec![];
    let mut open = vec![];
    for tok in tokens(sql) {
        let at = tok.text.as_ptr() as usize - sql.as_ptr() as usize;
        match (tok.kind, tok.text) {
            (Kind::Other, "(") => open.push(line_of(at)),
            (Kind::Other, ")") => {
                if let Some(start) = open.pop() {
                    found.push(FoldRegion { start, end: line_of(at) });
                }
            }
            (Kind::Other, t) if t.starts_with("/*") => found.push(FoldRegion { start: line_of(at), end: line_of(at + t.len().saturating_sub(1)) }),
            _ => {}
        }
    }
    found.retain(|r| r.end > r.start);
    // Outermost first within each start line, then keep just that one.
    found.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    found.dedup_by_key(|r| r.start);
    found
}

#[cfg(test)]
mod tests {
    use super::{fold_regions, FoldRegion};

    fn spans(sql: &str) -> Vec<(usize, usize)> {
        fold_regions(sql).into_iter().map(|FoldRegion { start, end }| (start, end)).collect()
    }

    #[test]
    fn brackets_over_several_lines() {
        let sql = "WITH j AS (\n  SELECT\n    '(' AS id\n)\nSELECT count(*)\nFROM t";
        assert_eq!(spans(sql), [(0, 3)]);
    }

    #[test]
    fn outermost_per_line_and_nested_ones() {
        let sql = "SELECT ((\n 1 + (2\n * 3)\n))";
        assert_eq!(spans(sql), [(0, 3), (1, 2)]);
    }

    #[test]
    fn comments_and_quotes() {
        let sql = "/* one\n two */\nSELECT ')' -- (\n, x";
        assert_eq!(spans(sql), [(0, 1)]);
        assert!(spans("SELECT (1\n").is_empty());
    }
}
