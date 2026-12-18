//! Cells as the clipboard carries them to and from a spreadsheet: tab-separated lines,
//! a cell that holds a tab, a line break or a leading quote in double quotes.

use crate::domain::Cell;

/// One line of cells; NULL is empty.
pub(super) fn line<'a>(cells: impl Iterator<Item = &'a Cell>) -> String {
    cells.map(|c| quoted(c.as_deref().unwrap_or(""))).collect::<Vec<_>>().join("\t")
}

fn quoted(v: &str) -> String {
    if v.starts_with('"') || v.contains(['\t', '\n', '\r']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// The rows of `text`. Unlike `parse_csv`, empty lines stay, so a column copied with an
/// empty cell in it keeps its rows in place, and a quote inside a cell is just a quote.
pub(super) fn parse(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![]];
    let mut cell = String::new();
    let mut quoted = false;
    let mut at_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let starts = std::mem::replace(&mut at_start, false);
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted || starts => quoted = !quoted,
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\t' | '\n' if !quoted => {
                push_cell(&mut rows, &mut cell);
                at_start = true;
                if c == '\n' {
                    rows.push(vec![]);
                }
            }
            _ => cell.push(c),
        }
    }
    // A spreadsheet ends its last line with a line break: no row after it.
    if cell.is_empty() && rows.len() > 1 && rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    } else {
        push_cell(&mut rows, &mut cell);
    }
    rows
}

fn push_cell(rows: &mut [Vec<String>], cell: &mut String) {
    if let Some(row) = rows.last_mut() {
        row.push(std::mem::take(cell));
    }
}

#[cfg(test)]
mod tests {
    use super::{line, parse};

    #[test]
    fn empty_cells_and_quotes_keep_their_place() {
        assert_eq!(parse("a\n\nb\n"), [vec!["a"], vec![""], vec!["b"]]);
        assert_eq!(parse("1\t\r\n\t2"), [vec!["1", ""], vec!["", "2"]]);
        assert_eq!(parse("\"two\nlines\"\t5\" nail"), [vec!["two\nlines", "5\" nail"]]);
        assert_eq!(parse("one"), [vec!["one"]]);
    }

    #[test]
    fn a_line_reads_back_as_the_same_cells() {
        let cells = [Some("a\tb".to_string()), None, Some("\"q\" x\ny".to_string())];
        let text = line(cells.iter());
        assert_eq!(text, "\"a\tb\"\t\t\"\"\"q\"\" x\ny\"");
        assert_eq!(parse(&text), [vec!["a\tb", "", "\"q\" x\ny"]]);
    }
}
