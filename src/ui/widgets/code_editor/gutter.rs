//! The column left of the editor: the number of each line (wrapped rows get none),
//! and a ⊟ / ⊞ marker on lines a region can fold from, with a guide down to its last
//! line. A click on a marker, or on the `⋯` after a folded line, toggles it.

use eframe::egui::{self, pos2, vec2, Align2, CursorIcon, FontId, Galley, Id, Pos2, Rect, Sense, Stroke, Ui};

use super::projection::Folds;
use crate::sql::FoldRegion;
use crate::ui::theme::pal;

/// Room for the fold markers, right of the numbers.
const MARKER_WIDTH: f32 = 14.0;
const BOX: f32 = 9.0;

pub(super) struct Gutter<'a> {
    pub rect: Rect,
    pub galley: &'a Galley,
    pub galley_pos: Pos2,
    /// The whole text's line of each shown line.
    pub lines: &'a [usize],
    pub regions: &'a [FoldRegion],
    /// (byte, char) where each line of the whole text starts.
    pub starts: &'a [(usize, usize)],
    pub min_lines: usize,
    pub font: FontId,
}

/// One shown line on screen: its rows' top and bottom, and where its text ends.
#[derive(Clone, Copy)]
struct Placed {
    top: f32,
    bottom: f32,
    right: f32,
}

/// Wide enough for numbers up to `lines`.
pub(super) fn width(ui: &Ui, font: &FontId, lines: usize) -> f32 {
    let digit = ui.fonts_mut(|f| f.glyph_width(font, '0'));
    10.0 + digit * lines.to_string().len() as f32 + MARKER_WIDTH
}

/// Draws the gutter; returns whether a fold was opened or closed.
pub(super) fn show(ui: &mut Ui, id: Id, g: &Gutter, folds: &mut Folds) -> bool {
    let placed = place_lines(g);
    let painter = ui.painter();
    painter.rect_filled(g.rect, 0.0, pal().header_bg);
    let clip = ui.clip_rect();
    for (i, (&line, p)) in g.lines.iter().zip(&placed).enumerate().filter(|(_, (_, p))| p.bottom >= clip.top() && p.top <= clip.bottom()) {
        number(ui, g, p.top, line + 1);
        if let Some(r) = region_at(g, line) {
            marker(ui, g, (i, p), (r, folds.contains(&g.starts[r.start].1)), &placed);
        }
    }
    filler_numbers(ui, g, &placed);
    let mut toggled = None;
    let resp = ui.interact(g.rect, id.with("fold_gutter"), Sense::click());
    let hovered = resp.hover_pos().and_then(|pos| line_under(g, &placed, pos.y)).and_then(|line| region_at(g, line));
    if hovered.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        toggled = hovered;
    }
    toggled = toggled.or_else(|| badges(ui, id, g, &placed, folds));
    let Some(r) = toggled else { return false };
    let key = g.starts[r.start].1;
    match folds.iter().position(|&k| k == key) {
        Some(i) => {
            folds.remove(i);
        }
        None => folds.push(key),
    }
    true
}

/// Where each shown line is: the rows of a wrapped line belong to it.
fn place_lines(g: &Gutter) -> Vec<Placed> {
    let mut placed: Vec<Placed> = vec![];
    let mut starts_line = true;
    for row in &g.galley.rows {
        let r = row.rect().translate(g.galley_pos.to_vec2());
        match placed.last_mut().filter(|_| !starts_line) {
            Some(p) => {
                p.bottom = r.bottom();
                p.right = r.right();
            }
            None => placed.push(Placed { top: r.top(), bottom: r.bottom(), right: r.right() }),
        }
        starts_line = row.ends_with_newline;
    }
    placed
}

fn region_at<'a>(g: &Gutter<'a>, line: usize) -> Option<&'a FoldRegion> {
    g.regions.binary_search_by_key(&line, |r| r.start).ok().map(|i| &g.regions[i])
}

fn line_under(g: &Gutter, placed: &[Placed], y: f32) -> Option<usize> {
    placed.iter().position(|p| p.top <= y && y < p.bottom).and_then(|i| g.lines.get(i).copied())
}

fn number(ui: &Ui, g: &Gutter, top: f32, n: usize) {
    let at = pos2(g.rect.right() - MARKER_WIDTH - 2.0, top);
    ui.painter().text(at, Align2::RIGHT_TOP, n.to_string(), g.font.clone(), pal().muted);
}

/// Numbers for the empty rows the editor shows below the text, up to `min_lines`.
fn filler_numbers(ui: &Ui, g: &Gutter, placed: &[Placed]) {
    let (Some(last), Some(&last_line)) = (placed.last(), g.lines.last()) else { return };
    let row = ui.fonts_mut(|f| f.row_height(&g.font));
    for k in 1..=g.min_lines.saturating_sub(placed.len()) {
        number(ui, g, last.top + row * k as f32, last_line + 1 + k);
    }
}

/// ⊟ with a guide to the region's last line, or ⊞ when folded.
fn marker(ui: &Ui, g: &Gutter, (i, p): (usize, &Placed), (r, folded): (&FoldRegion, bool), placed: &[Placed]) {
    let row_h = g.galley.rows.first().map_or(16.0, |row| row.rect().height());
    let c = pos2(g.rect.right() - MARKER_WIDTH / 2.0 - 1.0, p.top + row_h / 2.0);
    let b = Rect::from_center_size(c, vec2(BOX, BOX));
    let stroke = Stroke::new(1.0, pal().muted);
    let painter = ui.painter();
    painter.rect_filled(b, 1.0, pal().surface);
    painter.rect_stroke(b, 1.0, stroke, egui::StrokeKind::Inside);
    painter.line_segment([pos2(b.left() + 2.0, c.y), pos2(b.right() - 2.0, c.y)], stroke);
    if folded {
        painter.line_segment([pos2(c.x, b.top() + 2.0), pos2(c.x, b.bottom() - 2.0)], stroke);
        return;
    }
    let Some(end) = g.lines[i..].iter().position(|&l| l == r.end).and_then(|k| placed.get(i + k)) else { return };
    let y = end.top + row_h / 2.0;
    painter.line_segment([pos2(c.x, b.bottom()), pos2(c.x, y)], stroke);
    painter.line_segment([pos2(c.x, y), pos2(g.rect.right(), y)], stroke);
}

/// The `⋯` after each folded line; returns the region whose badge was clicked.
fn badges<'a>(ui: &mut Ui, id: Id, g: &Gutter<'a>, placed: &[Placed], folds: &Folds) -> Option<&'a FoldRegion> {
    let mut clicked = None;
    for (&line, p) in g.lines.iter().zip(placed) {
        let Some(r) = region_at(g, line).filter(|r| folds.contains(&g.starts[r.start].1)) else { continue };
        let rect = Rect::from_min_size(pos2(p.right + 6.0, p.top + 2.0), vec2(22.0, (p.bottom - p.top - 4.0).max(10.0)));
        let resp = ui.interact(rect, id.with(("fold_badge", line)), Sense::click()).on_hover_text("Show the folded lines");
        let fill = if resp.hovered() { pal().hover_bg } else { pal().faint_bg };
        ui.painter().rect(rect, 3.0, fill, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "⋯", g.font.clone(), pal().muted);
        if resp.clicked() {
            clicked = Some(r);
        }
    }
    clicked
}
