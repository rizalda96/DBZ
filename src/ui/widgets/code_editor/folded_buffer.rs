//! What the `TextEdit` edits while regions are folded: it sees the shown text, and
//! every change lands in the whole text at the matching place.

use std::ops::Range;

use eframe::egui::text::CharIndex;
use eframe::egui::TextBuffer;

use super::projection::{shift_for_delete, shift_for_insert, Folds, Projection};
use crate::sql::fold_regions;

pub(super) struct FoldedBuffer<'a> {
    pub full: &'a mut String,
    pub folds: Folds,
    pub view: Projection,
    /// A fold opened or went away during the edits (the undo history no longer fits).
    pub folds_changed: bool,
}

/// `type_id` needs a `'static` type; the buffer borrows the text.
struct Marker;

impl<'a> FoldedBuffer<'a> {
    pub fn new(full: &'a mut String, folds: Folds) -> Self {
        let view = Projection::new(full, &fold_regions(full), &folds);
        FoldedBuffer { full, folds, view, folds_changed: false }
    }

    /// The whole text of shown chars `a..b`, folded parts included.
    pub fn full_slice(&self, a: usize, b: usize) -> String {
        let (fa, fb, _) = self.view.range_to_full(a, b);
        self.full.chars().skip(fa).take(fb - fa).collect()
    }

    /// Drops folds whose region the edit broke, then shows the text again.
    fn refresh(&mut self) {
        let regions = fold_regions(self.full);
        let before = self.folds.len();
        let starts = super::projection::line_starts(self.full);
        self.folds.retain(|k| regions.iter().any(|r| starts[r.start].1 == *k));
        self.folds_changed |= self.folds.len() != before;
        self.view = Projection::new(self.full, &regions, &self.folds);
    }
}

fn byte_at(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |(b, _)| b)
}

impl TextBuffer for FoldedBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.view.visible
    }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        let at = self.view.to_full(char_index.0);
        let n = text.chars().count();
        let b = byte_at(self.full, at);
        self.full.insert_str(b, text);
        shift_for_insert(&mut self.folds, at, text, n);
        self.refresh();
        n
    }

    fn delete_char_range(&mut self, char_range: Range<CharIndex>) {
        let (fa, fb, touched) = self.view.range_to_full(char_range.start.0, char_range.end.0);
        if !touched.is_empty() {
            self.folds.retain(|k| !touched.contains(k));
            self.folds_changed = true;
        }
        let (ba, bb) = (byte_at(self.full, fa), byte_at(self.full, fb));
        self.full.replace_range(ba..bb, "");
        shift_for_delete(&mut self.folds, fa, fb);
        self.refresh();
    }

    /// Undo and redo: only the part that differs is replaced, so folded text stays.
    fn replace_with(&mut self, text: &str) {
        let old: Vec<char> = self.view.visible.chars().collect();
        let new: Vec<char> = text.chars().collect();
        let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..].iter().rev().zip(new[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
        if old.len() - suffix > prefix {
            self.delete_char_range(CharIndex(prefix)..CharIndex(old.len() - suffix));
        }
        let middle: String = new[prefix..new.len() - suffix].iter().collect();
        if !middle.is_empty() {
            self.insert_text(&middle, CharIndex(prefix));
        }
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Marker>()
    }
}
