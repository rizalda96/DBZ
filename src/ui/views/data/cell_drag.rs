//! Stretching the block of selected cells with the pointer: while the button is held
//! the block runs to the cell under it, and past the edges the grid scrolls along.

use eframe::egui::{self, vec2, Rangef, Rect, Ui};

use super::row_gutter::{GUTTER_WIDTH, ROW_HEIGHT};
use super::DataTab;

/// How far the grid moves sideways each frame the pointer is past its edge.
const SIDE_STEP: f32 = 14.0;

/// Where the cells are on screen: `columns` sideways, `rows` the viewport they scroll
/// in, scrolled down by `offset_y`.
pub(super) struct Cells<'a> {
    pub columns: &'a [Rangef],
    pub rows: Rect,
    pub offset_y: f32,
}

/// Called inside the sideways scroll area, so it can scroll it.
pub(super) fn follow(ui: &Ui, t: &mut DataTab, at: &Cells) {
    if !t.dragging {
        return;
    }
    let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
    t.dragging = down;
    let (true, Some(p), Some(last)) = (down, pointer, t.rows.len().checked_sub(1)) else { return };
    let view = ui.clip_rect();
    let (left, right) = (view.left() + GUTTER_WIDTH, view.right());
    let x = p.x.clamp(left, right.max(left));
    let r = (((p.y - at.rows.top() + at.offset_y) / ROW_HEIGHT).floor().max(0.0) as usize).min(last);
    let Some(c) = at.columns.iter().position(|col| x < col.max).or(at.columns.len().checked_sub(1)) else { return };
    t.extend_to(r, c);
    if !at.rows.y_range().contains(p.y) {
        t.scroll_to = Some(r);
        ui.ctx().request_repaint();
    }
    // A positive delta moves the content right, towards its left end.
    let side = if p.x < left { SIDE_STEP } else if p.x > right { -SIDE_STEP } else { 0.0 };
    if side != 0.0 {
        ui.scroll_with_delta_animation(vec2(side, 0.0), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
}
