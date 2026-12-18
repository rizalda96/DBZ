//! The editable data grid, with the frozen row gutter drawn over its left edge.

use eframe::egui::{self, pos2, vec2, Align, Rangef, Rect, RichText, Sense, Stroke, Ui};
use egui_extras::{Column, TableBuilder, TableRow};

use super::cell_drag::{self, Cells};
use super::cell_menu::{self, CellCmd};
use super::row_gutter::{self, Placed, GUTTER_WIDTH, HEADER_HEIGHT, ROW_HEIGHT};
use super::{cell_editor, grid_keys, reload, DataTab};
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
    /// Where the cell to scroll to sideways was drawn, and where to put it: the middle
    /// for a match the find bar just selected, the nearest edge after a key.
    reveal: Option<(Rect, Option<Align>)>,
    /// Each column's place on screen.
    columns: Vec<Rangef>,
}

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, editable: bool, acts: &mut Vec<Act>) {
    heal_scroll(ui, ("dgrid_h", t.id));
    grid_keys::handle(ui, t, ui.available_rect_before_wrap(), editable);
    let mut ev = Events::default();
    // TableBuilder only scrolls vertically; wide tables need an outer horizontal scroll.
    let out = egui::ScrollArea::horizontal().id_salt(("dgrid_h", t.id)).auto_shrink(false).show(ui, |ui| {
        let rows = table(ui, t, editable, &mut ev);
        // Here, not in the cell: the rows' own (vertical) scroll area would take the target.
        // Sideways only: the rows were already scrolled to it, and its height may be off-screen.
        if let Some((cell, align)) = ev.reveal.take() {
            // The gutter covers the left edge of the view.
            let x = Rangef::new(cell.left() - GUTTER_WIDTH, cell.right());
            ui.scroll_to_rect(Rect::from_x_y_ranges(x, ui.clip_rect().y_range()), align);
        }
        cell_drag::follow(ui, t, &Cells { columns: &ev.columns, rows: rows.inner_rect, offset_y: rows.state.clamped_offset().y });
        rows
    });
    let placed = Placed { view: out.inner_rect, body: out.inner.inner_rect, offset_y: out.inner.state.clamped_offset().y };
    // After the table, so it covers the cells scrolled under it and gets their clicks.
    row_gutter::show(ui, t, &placed);
    apply(ui, t, ev, acts);
    grid_keys::take_focus(ui, t);
}

/// The table, its first column left empty for the gutter; returns the rows' scroll area.
fn table(ui: &mut Ui, t: &mut DataTab, editable: bool, ev: &mut Events) -> egui::scroll_area::ScrollAreaOutput<()> {
    let keys: Vec<bool> = t.columns.iter().map(|c| t.fields.iter().any(|f| &f.name == c && f.key)).collect();
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut tb = TableBuilder::new(ui)
        .id_salt(("dgrid", t.id))
        .striped(true)
        .sense(Sense::click_and_drag())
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
            let (_, resp) = h.col(|ui| {
                ev.columns.push(ui.max_rect().x_range());
                header(ui, c, keys[i], &t.order);
            });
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
        let mut cell = Rect::NOTHING;
        let (_, resp) = row.col(|ui| {
            cell = ui.max_rect();
            draw_cell(ui, t, r, c, editing_here);
        });
        // The response of a cell outside the view has no rect, so take the cell's own;
        // still none (not laid out yet): try again next frame.
        if t.find.reveal && t.sel == Some((r, c)) && cell.is_finite() {
            t.find.reveal = false;
            ev.reveal = Some((cell, Some(Align::Center)));
        } else if t.show_cell == Some((r, c)) && cell.is_finite() {
            t.show_cell = None;
            ev.reveal = Some((cell, None));
        }
        if editing_here {
            continue;
        }
        press(&resp, t, (r, c));
        if resp.double_clicked() && editable {
            ev.start_edit = Some((r, c));
        }
        context_menu(&resp, |ui| {
            if let Some(cmd) = cell_menu::show(ui, editable, t.many_cells()) {
                ev.cmd = Some((r, c, cmd));
            }
        });
    }
}

/// A press selects the cell and starts a block that follows the pointer; with Shift it
/// stretches the block to here. A right-click keeps a selection it is inside of, so its
/// menu acts on all of it.
fn press(resp: &egui::Response, t: &mut DataTab, (r, c): (usize, usize)) {
    let (pressed, shift) = resp.ctx.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift));
    if resp.clicked() && t.dragging {
        // The press was handled; egui takes the keyboard away at the release.
        t.take_keys = true;
    } else if resp.clicked() || (pressed && resp.is_pointer_button_down_on()) {
        t.press_cell(r, c, shift);
    } else if resp.secondary_clicked() && t.cell_selected(r, c) {
        t.commit_edit();
        t.sel = Some((r, c));
    } else if resp.secondary_clicked() {
        t.commit_edit();
        t.select_cell(r, c);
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
    let selected = t.cell_selected(r, c);
    if selected && !editing_here {
        ui.painter().rect_filled(rect, 0.0, pal().sel_bg);
    }
    cell_lines(ui, rect);
    // Among several selected cells, the one typed into.
    if t.sel == Some((r, c)) && t.many_cells() {
        ui.painter().rect_stroke(rect.shrink(1.0), 0.0, Stroke::new(1.0, pal().accent), egui::StrokeKind::Inside);
    }
    if editing_here {
        cell_editor::show(ui, t);
    } else {
        let color = if rs.deleted { pal().muted } else { pal().text };
        cell_text(ui, &rs.cur[c], color);
    }
}

fn apply(ui: &Ui, t: &mut DataTab, ev: Events, acts: &mut Vec<Act>) {
    if let Some(i) = ev.header_click {
        t.toggle_order(i);
        reload(t, acts);
    }
    if let Some((r, c)) = ev.start_edit {
        t.edit_clicked(r, c);
    }
    if let Some((r, c, cmd)) = ev.cmd {
        cell_menu::apply(ui, t, (r, c), cmd, acts);
    }
    // Both take effect in the next frame.
    if t.scroll_to.is_some() || t.editing.as_ref().is_some_and(|e| e.focus) {
        ui.ctx().request_repaint();
    }
}
