//! Ctrl+/ in the SQL editor: comments out the lines a selection touches with `-- `,
//! or takes the comment off again when every one of them already has it. `--`
//! comments work on every server; MySQL wants the space after them.

/// What goes in front of a line.
const MARK: &str = "--";

/// One change to a line: at char offset `at` (in the whole text) `removed` chars go
/// and `inserted` chars come.
struct Edit {
    at: usize,
    removed: usize,
    inserted: usize,
}

/// Toggles the comment on the lines `(start, end)` touches (char offsets, as the
/// editor's cursor counts them). Returns the new text and the selection moved with it.
pub fn toggle_line_comment(text: &str, (start, end): (usize, usize)) -> (String, (usize, usize)) {
    let (start, end) = (start.min(end), start.max(end));
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let starts = line_starts(&lines);
    let line_of = |c: usize| starts.iter().rposition(|&s| s <= c).unwrap_or(0);
    let first = line_of(start);
    let mut last = line_of(end);
    // A selection ending at the very start of a line doesn't take that line in.
    if last > first && end == starts[last] {
        last -= 1;
    }
    let has_code = |l: &String| !l.trim().is_empty();
    let code: Vec<usize> = (first..=last).filter(|&i| has_code(&lines[i])).collect();
    let uncomment = !code.is_empty() && code.iter().all(|&i| lines[i].trim_start().starts_with(MARK));
    let edits: Vec<Edit> = if uncomment {
        code.iter().map(|&i| take_off(&mut lines[i], starts[i])).collect()
    } else {
        // Blank lines are only commented when nothing else is selected.
        let targets: Vec<usize> = if code.is_empty() { (first..=last).collect() } else { code };
        let indent = targets.iter().map(|&i| indent_of(&lines[i])).min().unwrap_or(0);
        targets.iter().map(|&i| put_on(&mut lines[i], starts[i], indent)).collect()
    };
    let caret = start == end;
    let moved = (shift(start, &edits, caret), shift(end, &edits, true));
    (lines.join("\n"), moved)
}

/// Char offset where each line starts.
fn line_starts(lines: &[String]) -> Vec<usize> {
    let mut at = 0;
    lines
        .iter()
        .map(|l| {
            let s = at;
            at += l.chars().count() + 1;
            s
        })
        .collect()
}

/// Leading spaces and tabs, in chars.
fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

/// Byte offset of char `n` in `line`.
fn byte_at(line: &str, n: usize) -> usize {
    line.char_indices().nth(n).map_or(line.len(), |(b, _)| b)
}

/// Puts `-- ` in `line` at column `indent`.
fn put_on(line: &mut String, line_start: usize, indent: usize) -> Edit {
    let mark = format!("{} ", MARK);
    line.insert_str(byte_at(line, indent), &mark);
    Edit { at: line_start + indent, removed: 0, inserted: mark.chars().count() }
}

/// Takes `--` (and one space after it) off a commented `line`.
fn take_off(line: &mut String, line_start: usize) -> Edit {
    let indent = indent_of(line);
    let from = byte_at(line, indent);
    let space = line[from + MARK.len()..].starts_with(' ');
    let removed = MARK.len() + usize::from(space);
    line.replace_range(from..from + removed, "");
    Edit { at: line_start + indent, removed, inserted: 0 }
}

/// Where char offset `c` ends up after `edits`. An insertion right at `c` moves it
/// only when `with_insert_at` (a caret, or the end of a selection).
fn shift(c: usize, edits: &[Edit], with_insert_at: bool) -> usize {
    let mut delta: isize = 0;
    for e in edits {
        let before = e.at < c || (e.at == c && with_insert_at && e.inserted > 0);
        if !before {
            continue;
        }
        // Inside a removed mark: land where it was.
        let removed = e.removed.min(c - e.at);
        delta += e.inserted as isize - removed as isize;
    }
    (c as isize + delta).max(0) as usize
}

#[cfg(test)]
mod tests {
    use super::toggle_line_comment;

    #[test]
    fn caret_line_comes_and_goes() {
        let (t, sel) = toggle_line_comment("SELECT 1;\nSELECT 2;", (12, 12));
        assert_eq!((t.as_str(), sel), ("SELECT 1;\n-- SELECT 2;", (15, 15)));
        let (t, sel) = toggle_line_comment(&t, sel);
        assert_eq!((t.as_str(), sel), ("SELECT 1;\nSELECT 2;", (12, 12)));
    }

    #[test]
    fn selection_comments_at_the_smallest_indent_and_skips_blank_lines() {
        let text = "SELECT *\n  FROM t\n\n  WHERE a = 1\nORDER BY a";
        // From the start of line 1 to the start of the last line, which is left out.
        let (t, sel) = toggle_line_comment(text, (0, 33));
        assert_eq!(t, "-- SELECT *\n--   FROM t\n\n--   WHERE a = 1\nORDER BY a");
        assert_eq!(sel, (0, 42));
        let (back, _) = toggle_line_comment(&t, sel);
        assert_eq!(back, text);
    }

    #[test]
    fn mixed_lines_get_commented_and_marks_without_space_come_off() {
        let (t, _) = toggle_line_comment("--a\nb", (0, 5));
        assert_eq!(t, "-- --a\n-- b");
        let (t, sel) = toggle_line_comment("  --a\n  -- b", (0, 12));
        assert_eq!((t.as_str(), sel), ("  a\n  b", (0, 7)));
    }

    #[test]
    fn empty_line_and_unicode() {
        assert_eq!(toggle_line_comment("", (0, 0)), ("-- ".to_string(), (3, 3)));
        let (t, sel) = toggle_line_comment("SELECT 'é';\nx", (0, 4));
        assert_eq!((t.as_str(), sel), ("-- SELECT 'é';\nx", (0, 7)));
    }
}
