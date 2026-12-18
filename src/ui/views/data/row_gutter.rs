//! The row gutter on the left of the data grid. It stays put while the grid scrolls
//! sideways: the table keeps an empty first column, and the gutter is drawn over the
//! left edge of the visible area once the table is done. A click picks a row,
//! Shift+click or a drag picks a run of rows, and the header corner picks them all.

use eframe::egui::{self, pos2, vec2, Painter, Rect, Sense, Stroke, Ui};

use super::DataTab;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{pal, CHANGED_DOT};
use crate::ui::widgets::{arrow, Arrow};

pub(super) const GUTTER_WIDTH: f32 = 36.0;
pub(super) const ROW_HEIGHT: f32 = 22.0;
pub(super) const HEADER_HEIGHT: f32 = 24.0;

/// Where the table ended up on screen this frame.
pub(super) struct Placed {
    /// The visible part of the sideways scroll area.
    pub view: Rect,
    /// The rows' viewport, under the header.
    pub body: Rect,
    /// How far the rows are scrolled down.
    pub offset_y: f32,
}

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, at: &Placed) {
    let left = at.view.left();
    let corner = Rect::from_min_size(pos2(left, at.body.top() - HEADER_HEIGHT), vec2(GUTTER_WIDTH, HEADER_HEIGHT));
    let strip = Rect::from_min_max(pos2(left, at.body.top()), pos2(left + GUTTER_WIDTH, at.body.bottom()));
    paint_corner(ui.painter(), corner);
    paint_rows(&ui.painter().with_clip_rect(strip), t, at, strip);
    let all = ui.interact(corner, ui.scope_id().with(("dgutter_all", t.id)), Sense::click()).on_hover_text("Select every record on this page");
    if all.clicked() {
        t.pick_all_rows();
    }
    let resp = ui.interact(strip, ui.scope_id().with(("dgutter", t.id)), Sense::click_and_drag());
    pointer(ui, t, at, &resp);
}

/// A press picks the row under the pointer (Shift extends); holding and moving
/// extends the pick, scrolling when the pointer leaves the rows.
fn pointer(ui: &Ui, t: &mut DataTab, at: &Placed, resp: &egui::Response) {
    let Some(last) = t.rows.len().checked_sub(1) else { return };
    if resp.clicked() {
        // egui takes the keyboard from the grid at the release.
        t.take_keys = true;
    }
    if !resp.is_pointer_button_down_on() {
        return;
    }
    let Some(p) = resp.interact_pointer_pos() else { return };
    let r = (((p.y - at.body.top() + at.offset_y) / ROW_HEIGHT).floor().max(0.0) as usize).min(last);
    let (pressed, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift));
    if pressed {
        t.pick_rows(r, shift);
    } else if t.row_pick.is_some_and(|(_, end)| end != r) {
        t.pick_rows(r, true);
    }
    if p.y > at.body.bottom() || p.y < at.body.top() {
        t.scroll_to = Some(r);
        ui.ctx().request_repaint();
    }
}

fn paint_corner(p: &Painter, rect: Rect) {
    p.rect_filled(rect, 0.0, pal().header_bg);
    lines(p, rect);
}

/// The visible rows' gutter cells: picked ones highlighted, each with its marker.
fn paint_rows(p: &Painter, t: &DataTab, at: &Placed, strip: Rect) {
    p.rect_filled(strip, 0.0, pal().header_bg);
    let first = (at.offset_y / ROW_HEIGHT).floor().max(0.0) as usize;
    let shown = (at.body.height() / ROW_HEIGHT).ceil() as usize + 1;
    for r in (first..first + shown).take_while(|r| *r < t.rows.len()) {
        let top = at.body.top() + r as f32 * ROW_HEIGHT - at.offset_y;
        let cell = Rect::from_min_size(pos2(strip.left(), top), vec2(GUTTER_WIDTH, ROW_HEIGHT));
        if t.row_picked(r) {
            p.rect_filled(cell, 0.0, pal().sel_bg);
        }
        lines(p, cell);
        marker(p, t, r, cell);
    }
}

/// Right and bottom border.
fn lines(p: &Painter, rect: Rect) {
    let stroke = Stroke::new(1.0, pal().grid_line);
    p.line_segment([rect.right_top(), rect.right_bottom()], stroke);
    p.line_segment([rect.left_bottom(), rect.right_bottom()], stroke);
}

/// Deleted / new / changed / selected marker.
fn marker(p: &Painter, t: &DataTab, r: usize, cell: Rect) {
    let rs = &t.rows[r];
    let mr = Rect::from_center_size(pos2(cell.left() + 13.0, cell.center().y), vec2(12.0, 12.0));
    if rs.deleted {
        icons::paint(p, mr, Icon::Delete);
    } else if rs.orig.is_none() {
        icons::paint(p, mr, Icon::Add);
    } else if rs.changed() {
        p.circle_filled(mr.center(), 3.5, CHANGED_DOT);
    } else if matches!(t.sel, Some((sr, _)) if sr == r) {
        arrow(p, mr.center(), 4.0, Arrow::Right, pal().accent);
    }
}
