//! The list of databases / tables / files in the Objects tab.

use eframe::egui::{self, vec2, Id, Modifiers, PointerButton, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui};
use egui_extras::{Column, TableBuilder, TableRow};

use super::menu::context_menu;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::pal;

/// Starting width of every column.
const COLUMN_WIDTH: f32 = 170.0;
/// Narrowest a column can be dragged.
const MIN_COLUMN_WIDTH: f32 = 80.0;
const HEADER_HEIGHT: f32 = 26.0;

/// What happened in the list outside one row.
pub enum TableEv {
    /// A click on empty space: pick nothing.
    BlankClick,
    /// A drag that started on empty space covers rows `.0..=.1`.
    Band(usize, usize),
}

pub enum RowEv<'a> {
    /// Left click, with the modifier keys held (Shift/Ctrl pick several rows).
    Click(Modifiers),
    /// Right click, just before the row's menu opens.
    RightClick,
    /// A drag with the left button started on this row.
    DragStart,
    /// The drag moved onto this row: pick every row from where it started.
    DragTo,
    Double,
    Menu(&'a mut Ui),
}

/// What one row shows.
pub struct ObjRow {
    pub cells: Vec<String>,
    pub icon: Icon,
    pub selected: bool,
}

pub struct ObjectTable<'a> {
    pub headers: &'a [&'a str],
    pub rows: usize,
}

impl ObjectTable<'_> {
    /// Draws the table; `row(i)` describes row i and `on` receives clicks and menus.
    /// Returns a click or drag on the empty space around the rows.
    pub fn show(self, ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, row: impl Fn(usize) -> ObjRow, on: impl FnMut(usize, RowEv)) -> Option<TableEv> {
        ui.push_id(id, |ui| self.table(ui, row, on)).inner
    }

    fn table(&self, ui: &mut Ui, row: impl Fn(usize) -> ObjRow, mut on: impl FnMut(usize, RowEv)) -> Option<TableEv> {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let drag_id = ui.scope_id().with("row_drag");
        // The empty space under and beside the rows. Registered before the rows, so a row,
        // the header or the scroll bar under the pointer takes the click instead.
        let mut blank_rect = ui.available_rect_before_wrap();
        blank_rect.min.y += HEADER_HEIGHT;
        let blank = ui.interact(blank_rect, ui.scope_id().with("blank"), Sense::click_and_drag());
        let mut shown: Vec<(usize, Rect)> = Vec::new();
        // Every column starts the same width; the last no longer takes all the space left over.
        let column = Column::initial(COLUMN_WIDTH).at_least(MIN_COLUMN_WIDTH).clip(true);
        let tb = TableBuilder::new(ui).striped(false).sense(Sense::click_and_drag()).resizable(true).auto_shrink(false).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
        // A new salt, so widths saved by older versions (egui keeps them between runs) give way to these.
        let tb = tb.id_salt("equal_columns").columns(column, self.headers.len());
        tb.header(HEADER_HEIGHT, |mut h| {
            for l in self.headers {
                h.col(|ui| header(ui, l));
            }
        })
        .body(|body| {
            body.rows(24.0, self.rows, |mut tr| {
                let i = tr.index();
                if let Some(resp) = draw_row(&mut tr, &row(i)) {
                    shown.push((i, resp.rect));
                    row_events(i, &resp, &mut on);
                    drag_events(i, &resp, drag_id, &mut on);
                }
            });
        });
        if !ui.input(|i| i.pointer.primary_down()) {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
        }
        if blank.clicked() {
            return Some(TableEv::BlankClick);
        }
        band(ui, &blank, &shown)
    }
}

fn row_events(i: usize, resp: &Response, on: &mut impl FnMut(usize, RowEv)) {
    if resp.double_clicked() {
        on(i, RowEv::Double);
    } else if resp.clicked() {
        let mods = resp.ctx.input(|inp| inp.modifiers);
        on(i, RowEv::Click(mods));
    } else if resp.secondary_clicked() {
        on(i, RowEv::RightClick);
    }
    context_menu(resp, |ui| on(i, RowEv::Menu(ui)));
}

/// Dragging over rows picks every row between where the drag started and the pointer.
/// The last row reached is kept under `id` while the button is down.
fn drag_events(i: usize, resp: &Response, id: Id, on: &mut impl FnMut(usize, RowEv)) {
    let ctx = &resp.ctx;
    if resp.drag_started_by(PointerButton::Primary) {
        ctx.data_mut(|d| d.insert_temp(id, i));
        on(i, RowEv::DragStart);
        return;
    }
    let last: Option<usize> = ctx.data(|d| d.get_temp(id));
    if last.is_some_and(|l| l != i) && resp.contains_pointer() {
        ctx.data_mut(|d| d.insert_temp(id, i));
        on(i, RowEv::DragTo);
    }
}

/// While a drag from empty space goes on: draws its rectangle and returns the rows it
/// covers, among the rows on screen.
fn band(ui: &Ui, blank: &Response, shown: &[(usize, Rect)]) -> Option<TableEv> {
    if !blank.dragged_by(PointerButton::Primary) {
        return None;
    }
    let (origin, pos) = ui.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
    let area = Rect::from_two_pos(origin?, pos?);
    ui.painter().rect(area, 0.0, pal().accent.gamma_multiply(0.15), Stroke::new(1.0, pal().accent), StrokeKind::Inside);
    let mut covered = shown.iter().filter(|(_, r)| r.max.y > area.min.y && r.min.y < area.max.y).map(|(i, _)| *i);
    let first = covered.next()?;
    Some(TableEv::Band(first, covered.next_back().unwrap_or(first)))
}

fn header(ui: &mut Ui, label: &str) {
    let r = ui.max_rect();
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, pal().border));
    ui.painter().line_segment([r.right_top() + vec2(0.0, 5.0), r.right_bottom() - vec2(0.0, 5.0)], Stroke::new(1.0, pal().grid_line));
    ui.add_space(8.0);
    ui.label(RichText::new(label).color(pal().text_dim).size(12.5));
}

/// Draws the cells of one row; returns the response covering the whole row.
fn draw_row(tr: &mut TableRow, row: &ObjRow) -> Option<Response> {
    let mut all: Option<Response> = None;
    for (c, v) in row.cells.iter().enumerate() {
        let (_, resp) = tr.col(|ui| cell(ui, c, v, row));
        all = Some(match all {
            None => resp,
            Some(a) => a.union(resp),
        });
    }
    all
}

fn cell(ui: &mut Ui, c: usize, v: &str, row: &ObjRow) {
    if row.selected {
        ui.painter().rect_filled(ui.max_rect(), 0.0, pal().sel_bg);
    }
    ui.add_space(8.0);
    if c == 0 {
        let (ir, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        icons::paint(ui.painter(), ir, row.icon);
        ui.add_space(6.0);
    }
    let color = if c == 0 { pal().text } else { pal().text_dim };
    ui.add(egui::Label::new(RichText::new(v).color(color)).truncate().selectable(false));
}
