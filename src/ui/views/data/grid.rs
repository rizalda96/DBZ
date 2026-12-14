//! The editable data grid, with the frozen row gutter drawn over its left edge.

use eframe::egui::{self, pos2, vec2, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder, TableRow};

use super::cell_menu::{self, CellCmd};
use super::row_gutter::{self, Placed, GUTTER_WIDTH, HEADER_HEIGHT, ROW_HEIGHT};
use super::{reload, DataTab};
use crate::app::Act;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::pal;
use crate::ui::widgets::{arrow, cell_lines, cell_text, context_menu, header_cell, heal_scroll, Arrow, GRID_COLUMN_WIDTH};

/// What the user did in the grid this frame, applied after drawing.
#[derive(Default)]
struct Events {
    header_click: Option<usize>,
    start_edit: Option<(usize, usize)>,
    cmd: Option<(usize, usize, CellCmd)>,
    /// Where the match the find bar just selected was drawn, to scroll to it sideways.
    reveal: Option<egui::Rect>,
}

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, editable: bool, acts: &mut Vec<Act>) {
    heal_scroll(ui, ("dgrid_h", t.id));
    keyboard(ui, t, editable);
    let mut ev = Events::default();
    // TableBuilder only scrolls vertically; wide tables need an outer horizontal scroll.
    let out = egui::ScrollArea::horizontal().id_salt(("dgrid_h", t.id)).auto_shrink(false).show(ui, |ui| {
        let rows = table(ui, t, editable, &mut ev);
        // Here, not in the cell: the rows' own (vertical) scroll area would take the target.
        // Sideways only: the rows were already scrolled to it, and its height may be off-screen.
        if let Some(cell) = ev.reveal.take() {
            let target = egui::Rect::from_x_y_ranges(cell.x_range(), ui.clip_rect().y_range());
            ui.scroll_to_rect(target, Some(egui::Align::Center));
        }
        rows
    });
    let placed = Placed { view: out.inner_rect, body: out.inner.inner_rect, offset_y: out.inner.state.clamped_offset().y };
    // After the table, so it covers the cells scrolled under it and gets their clicks.
    row_gutter::show(ui, t, &placed);
    apply(ui, t, ev, acts);
}

/// The table, its first column left empty for the gutter; returns the rows' scroll area.
fn table(ui: &mut Ui, t: &mut DataTab, editable: bool, ev: &mut Events) -> egui::scroll_area::ScrollAreaOutput<()> {
    let keys: Vec<bool> = t.columns.iter().map(|c| t.fields.iter().any(|f| &f.name == c && f.key)).collect();
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut tb = TableBuilder::new(ui)
        .id_salt(("dgrid", t.id))
        .striped(true)
        .sense(Sense::click())
        .resizable(true)
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::exact(GUTTER_WIDTH));
    tb = tb.columns(Column::initial(GRID_COLUMN_WIDTH).at_least(40.0).clip(true), t.columns.len());
    if let Some(r) = t.scroll_to.take() {
        tb = tb.scroll_to_row(r, None);
    }
    tb.header(HEADER_HEIGHT, |mut h| {
        h.col(|ui| {
            header_cell(ui);
        });
        for (i, c) in t.columns.iter().enumerate() {
            let (_, resp) = h.col(|ui| header(ui, c, keys[i], &t.order));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click to sort").clicked() {
                ev.header_click = Some(i);
            }
        }
    })
    .body(|body| {
        let n_rows = t.rows.len();
        body.rows(ROW_HEIGHT, n_rows, |mut row| grid_row(&mut row, t, editable, ev));
    })
}

fn header(ui: &mut Ui, name: &str, key: bool, order: &Option<(String, bool)>) {
    let rect = header_cell(ui);
    ui.add_space(5.0);
    if key {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        icons::paint(ui.painter(), r, Icon::Key);
        ui.add_space(2.0);
    }
    ui.add(egui::Label::new(RichText::new(name).strong()).truncate().selectable(false));
    if let Some((_, desc)) = order.as_ref().filter(|(oc, _)| oc == name) {
        arrow(ui.painter(), pos2(rect.right() - 10.0, rect.center().y), 4.0, if *desc { Arrow::Down } else { Arrow::Up }, pal().accent);
    }
}

fn grid_row(row: &mut TableRow, t: &mut DataTab, editable: bool, ev: &mut Events) {
    let r = row.index();
    // The gutter is drawn over this column afterwards.
    row.col(|_| {});
    for c in 0..t.columns.len() {
        let editing_here = t.editing.as_ref().is_some_and(|e| e.row == r && e.col == c);
        let mut cell = egui::Rect::NOTHING;
        let (_, resp) = row.col(|ui| {
            cell = ui.max_rect();
            draw_cell(ui, t, r, c, editing_here);
        });
        // The response of a cell outside the view has no rect, so take the cell's own;
        // still none (not laid out yet): try again next frame.
        if t.find.reveal && t.sel == Some((r, c)) && cell.is_finite() {
            t.find.reveal = false;
            ev.reveal = Some(cell);
        }
        if editing_here {
            continue;
        }
        // A right-click inside picked rows keeps them, so its menu acts on all of them.
        if resp.clicked() || (resp.secondary_clicked() && !t.row_picked(r)) {
            t.commit_edit();
            t.sel = Some((r, c));
            t.row_pick = None;
        }
        if resp.double_clicked() && editable {
            ev.start_edit = Some((r, c));
        }
        context_menu(&resp, |ui| {
            if let Some(cmd) = cell_menu::show(ui, editable) {
                ev.cmd = Some((r, c, cmd));
            }
        });
    }
}

fn draw_cell(ui: &mut Ui, t: &mut DataTab, r: usize, c: usize, editing_here: bool) {
    let rect = ui.max_rect();
    let rs = &t.rows[r];
    let bg = if t.find_hit(r, c) {
        Some(pal().find_bg)
    } else if rs.deleted {
        Some(pal().deleted_bg)
    } else if rs.orig.is_none() {
        Some(pal().new_bg)
    } else if rs.orig.as_ref().is_some_and(|o| o[c] != rs.cur[c]) {
        Some(pal().edited_bg)
    } else {
        None
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, 0.0, bg);
    }
    if (t.sel == Some((r, c)) || t.row_picked(r)) && !editing_here {
        ui.painter().rect_filled(rect, 0.0, pal().sel_bg);
    }
    cell_lines(ui, rect);
    if editing_here {
        cell_editor(ui, t, rect.width());
    } else {
        let color = if rs.deleted { pal().muted } else { pal().text };
        cell_text(ui, &rs.cur[c], color);
    }
}

/// In-place text editor; Escape cancels, leaving the cell saves.
fn cell_editor(ui: &mut Ui, t: &mut DataTab, width: f32) {
    let Some(edit) = &mut t.editing else { return };
    let te = ui.add(egui::TextEdit::singleline(&mut edit.text).desired_width(width - 2.0).margin(egui::Margin::symmetric(4, 1)));
    if edit.focus {
        te.request_focus();
        edit.focus = false;
    } else if te.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            t.editing = None;
        } else {
            t.commit_edit();
        }
    }
}

/// Arrow keys / Tab move, Enter / F2 edit, Ctrl+C copies.
fn keyboard(ui: &Ui, t: &mut DataTab, editable: bool) {
    let no_focus = ui.ctx().memory(|m| m.focused().is_none());
    let Some((r, c)) = t.sel.filter(|_| t.editing.is_none() && no_focus) else { return };
    let last_row = t.rows.len().saturating_sub(1);
    let last_col = t.columns.len().saturating_sub(1);
    let (nr, nc) = ui.input(|i| {
        let down = i.key_pressed(egui::Key::ArrowDown);
        let up = i.key_pressed(egui::Key::ArrowUp);
        let right = i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Tab);
        let left = i.key_pressed(egui::Key::ArrowLeft);
        let nr = if down { (r + 1).min(last_row) } else if up { r.saturating_sub(1) } else { r };
        let nc = if right { (c + 1).min(last_col) } else if left { c.saturating_sub(1) } else { c };
        (nr, nc)
    });
    if (nr, nc) != (r, c) {
        t.sel = Some((nr, nc));
        t.row_pick = None;
        t.scroll_to = Some(nr);
    }
    if editable && r < t.rows.len() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::F2)) {
        t.start_edit(r, c);
    }
    let copy = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C));
    if copy && t.row_pick.is_some() {
        ui.ctx().copy_text(t.rows_text(&t.target_rows()));
    } else if let (true, Some(v)) = (copy, t.rows.get(r).and_then(|row| row.cur.get(c))) {
        ui.ctx().copy_text(v.clone().unwrap_or_default());
    }
}

fn apply(ui: &Ui, t: &mut DataTab, ev: Events, acts: &mut Vec<Act>) {
    if let Some(i) = ev.header_click {
        t.toggle_order(i);
        reload(t, acts);
    }
    if let Some((r, c)) = ev.start_edit {
        t.sel = Some((r, c));
        t.start_edit(r, c);
    }
    if let Some((r, c, cmd)) = ev.cmd {
        cell_menu::apply(ui, t, (r, c), cmd, acts);
    }
}
