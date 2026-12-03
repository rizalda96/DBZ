//! The text the editor shows while regions are folded: each folded region keeps its
//! first line and hides the rest. Maps char positions between that text and the whole
//! text. No egui here.

use crate::sql::FoldRegion;

/// Where each line of a text starts: (byte, char).
pub(super) fn line_starts(text: &str) -> Vec<(usize, usize)> {
    let mut starts = vec![(0, 0)];
    starts.extend(text.char_indices().enumerate().filter(|(_, (_, c))| *c == '\n').map(|(ci, (bi, _))| (bi + 1, ci + 1)));
    starts
}

/// The folds of a text: the char offsets where their first lines start.
pub(super) type Folds = Vec<usize>;

/// Hidden text: the end of a folded region's first line up to the end of its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chunk {
    /// Where it sits in the shown text (it comes before this char).
    at: usize,
    /// Its char length.
    len: usize,
    /// Its fold.
    fold: usize,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Projection {
    pub visible: String,
    /// The whole text's line of each shown line.
    pub lines: Vec<usize>,
    chunks: Vec<Chunk>,
}

impl Projection {
    /// `text` with the regions whose first line starts at a char offset in `folds`
    /// hidden; a fold inside another folded region stays hidden with it.
    pub fn new(text: &str, regions: &[FoldRegion], folds: &[usize]) -> Self {
        let starts = line_starts(text);
        let total = (text.len(), text.chars().count());
        // (byte, char) of the end of line `l`: its '\n', or the end of the text.
        let eol = |l: usize| starts.get(l + 1).map_or(total, |&(b, c)| (b - 1, c - 1));
        let mut p = Projection::default();
        let (mut shown_to, mut hidden_chars, mut next_line) = (0, 0, 0);
        for r in regions.iter().filter(|r| folds.contains(&starts[r.start].1)) {
            if r.start < next_line {
                continue;
            }
            let ((from_b, from_c), (to_b, to_c)) = (eol(r.start), eol(r.end));
            p.visible.push_str(&text[shown_to..from_b]);
            p.lines.extend(next_line..=r.start);
            p.chunks.push(Chunk { at: from_c - hidden_chars, len: to_c - from_c, fold: starts[r.start].1 });
            hidden_chars += to_c - from_c;
            shown_to = to_b;
            next_line = r.end + 1;
        }
        p.visible.push_str(&text[shown_to..]);
        p.lines.extend(next_line..starts.len());
        p
    }

    /// Nothing folded: every one of the text's `lines` shows (`visible` stays empty;
    /// the editor has the text itself).
    pub fn plain(lines: usize) -> Self {
        Projection { visible: String::new(), lines: (0..lines).collect(), chunks: vec![] }
    }

    /// The whole text's char for shown char `v`; at a fold, before what it hides.
    pub fn to_full(&self, v: usize) -> usize {
        v + self.chunks.iter().filter(|c| c.at < v).map(|c| c.len).sum::<usize>()
    }

    /// The shown char for the whole text's char `f`; inside a fold, where it sits.
    pub fn to_visible(&self, f: usize) -> usize {
        let mut hidden = 0;
        for c in &self.chunks {
            let start = c.at + hidden;
            if f <= start {
                break;
            }
            if f < start + c.len {
                return c.at;
            }
            hidden += c.len;
        }
        f - hidden
    }

    /// The whole text's chars for shown chars `a..b`: folds inside go with them;
    /// folds right at either end stay, and are returned so they can open.
    pub fn range_to_full(&self, a: usize, b: usize) -> (usize, usize, Vec<usize>) {
        let before = |v: usize, inclusive: bool| self.chunks.iter().filter(|c| c.at < v || (inclusive && c.at == v)).map(|c| c.len).sum::<usize>();
        let touched = if a < b { self.chunks.iter().filter(|c| c.at == a || c.at == b).map(|c| c.fold).collect() } else { vec![] };
        (a + before(a, true), b + before(b, false), touched)
    }

    /// Whether shown chars `a..b` take a whole fold with them.
    pub fn spans_fold(&self, a: usize, b: usize) -> bool {
        self.chunks.iter().any(|c| a < c.at && c.at < b)
    }
}

/// Moves fold offsets for `n` chars put at char `at` of the whole text (`text` is
/// what went in): a first line pushed down by a line break starts after it.
pub(super) fn shift_for_insert(folds: &mut Folds, at: usize, text: &str, n: usize) {
    let pushed = text.rfind('\n').map_or(0, |i| text[..=i].chars().count());
    for k in folds.iter_mut() {
        if *k > at {
            *k += n;
        } else if *k == at {
            *k += pushed;
        }
    }
}

/// Moves fold offsets for chars `a..b` of the whole text removed; a fold whose first
/// line lost its start goes.
pub(super) fn shift_for_delete(folds: &mut Folds, a: usize, b: usize) {
    folds.retain(|&k| k <= a || k >= b);
    for k in folds.iter_mut().filter(|k| **k >= b) {
        *k -= b - a;
    }
}
