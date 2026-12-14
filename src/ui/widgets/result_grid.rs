//! Read-only result grid used by the query editor and the Users list. Clicking a
//! column header asks the caller to sort by it. The gutter on the left picks whole rows
//! (Shift+click a run of them, the corner all), and a double-click (or Enter / F2) opens
//! a cell as text that can be selected and copied but not changed.

use eframe::egui::{self, pos2, vec2, CursorIcon, Id, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use super::grid::{arrow, cell_lines, cell_text, header_cell, heal_scroll, Arrow, GRID_COLUMN_WIDTH};
use super::menu::context_menu;
use crate::domain::{Cell, ResultSet, Row};
use crate::ui::theme::pal;

/// What is selected in a result grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridSel {
    /// (row, column) of the selected cell.
    pub cell: Option<(usize, usize)>,
    /// Rows picked in the gutter: (where the pick started, where it ends).
    pub rows: Option<(usize, usize)>,
    /// The cell open as read-only text.
    pub viewing: Option<(usize, usize)>,
}

impl GridSel {
    /// The picked rows, first to last.
    pub fn picked(&self) -> Option<std::ops::RangeInclusive<usize>> {
        self.rows.map(|(a, b)| a.min(b)..=a.max(b))
    }

    pub fn row_picked(&self, r: usize) -> bool {
        self.picked().is_some_and(|p| p.contains(&r))
    }

    /// A gutter click on row `r`; with `extend` (Shift) the pick runs from where it
    /// started, or the selected cell's row, to `r`.
    pub fn pick_rows(&mut self, r: usize, extend: bool) {
        let anchor = match (self.rows, self.cell) {
            (Some((a, _)), _) if extend => a,
            (None, Some((sr, _))) if extend => sr,
            _ => r,
        };
        self.rows = Some((anchor, r));
        self.cell = Some((r, self.cell.map_or(0, |(_, c)| c)));
        self.viewing = None;
    }

    /// The gutter's corner: every row.
    pub fn pick_all(&mut self, n_rows: usize) {
        let Some(last) = n_rows.checked_sub(1) else { return };
        self.rows = Some((0, last));
        self.viewing = None;
    }

    /// A click on a cell: it alone is selected.
    pub fn pick_cell(&mut self, r: usize, c: usize) {
        *self = GridSel { cell: Some((r, c)), ..GridSel::default() };
    }
}

/// The rows as tab-separated lines (NULL as empty), for the clipboard.
pub fn rows_text(rows: &[Row], picked: std::ops::RangeInclusive<usize>) -> String {
    let line = |row: &Row| row.iter().map(|v| v.as_deref().unwrap_or("")).collect::<Vec<_>>().join("\t");
    rows.iter().skip(*picked.start()).take(picked.count()).map(line).collect::<Vec<_>>().join("\n")
}

/// How the caller sorts the rows: not at all, or by a header click with `sorted` the
/// (column, descending) to mark.
#[derive(Clone, Copy)]
pub enum Sorting {
    None,
    ByHeader(Option<(usize, bool)>),
}

/// Draws `rs`. Returns the column whose header was clicked this frame, when the
/// caller sorts.
pub fn result_grid(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, rs: &ResultSet, sel: &mut GridSel, sorting: Sorting) -> Option<usize> {
    if rs.columns.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("  No result set").color(pal().muted));
        return None;
    }
    ui.push_id(id, |ui| {
        let view_id = ui.scope_id().with("cell_view");
        keyboard(ui, rs, sel, view_id);
        // TableBuilder only scrolls vertically; wide results need an outer horizontal scroll.
        heal_scroll(ui, "rgrid_h");
        egui::ScrollArea::horizontal().id_salt("rgrid_h").auto_shrink(false).show(ui, |ui| table(ui, rs, sel, sorting, view_id)).inner
    })
    .inner
}

fn table(ui: &mut Ui, rs: &ResultSet, sel: &mut GridSel, sorting: Sorting, view_id: Id) -> Option<usize> {
    let (columns, rows) = (&rs.columns, &rs.rows);
    let mut clicked = None;
    let mut open = None;
    let shift = ui.input(|i| i.modifiers.shift);
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut tb = TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .resizable(true)
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::exact(36.0));
    tb = tb.columns(Column::initial(GRID_COLUMN_WIDTH).at_least(40.0).clip(true), columns.len());
    tb.header(24.0, |mut h| {
        let (_, corner) = h.col(|ui| {
            header_cell(ui);
        });
        if clickable(corner).on_hover_text("Select every row").clicked() {
            sel.pick_all(rows.len());
        }
        for (i, c) in columns.iter().enumerate() {
            let Sorting::ByHeader(sorted) = sorting else {
                h.col(|ui| header(ui, c, None));
                continue;
            };
            let dir = sorted.filter(|(col, _)| *col == i).map(|(_, desc)| desc);
            let (_, resp) = h.col(|ui| header(ui, c, dir));
            if clickable(resp).on_hover_text("Click to sort").clicked() {
                clicked = Some(i);
            }
        }
    })
    .body(|body| {
        body.rows(22.0, rows.len(), |mut row| {
            let r = row.index();
            let picked = sel.row_picked(r);
            let (_, gutter) = row.col(|ui| {
                let rect = header_cell(ui);
                if picked {
                    ui.painter().rect_filled(rect, 0.0, pal().sel_bg);
                }
                if matches!(sel.cell, Some((sr, _)) if sr == r) {
                    arrow(ui.painter(), pos2(rect.left() + 13.0, rect.center().y), 4.0, Arrow::Right, pal().accent);
                }
            });
            if clickable(gutter).clicked() {
                sel.pick_rows(r, shift);
            }
            for (c, column) in columns.iter().enumerate() {
                let v = rows[r].get(c).unwrap_or(&None);
                if sel.viewing == Some((r, c)) {
                    row.col(|ui| viewer(ui, v, sel, view_id));
                    continue;
                }
                let lit = picked || sel.cell == Some((r, c));
                let (_, resp) = row.col(|ui| value_cell(ui, v, lit));
                // A right-click inside picked rows keeps them, so Copy takes all of them.
                if resp.clicked() || (resp.secondary_clicked() && !picked) {
                    sel.pick_cell(r, c);
                }
                if resp.double_clicked() {
                    open = Some((r, c));
                }
                let pick = sel.picked().filter(|_| picked);
                context_menu(&resp, |ui| copy_menu(ui, rows, (r, c), column, pick));
            }
        });
    });
    if let Some((r, c)) = open {
        open_viewer(ui.ctx(), sel, rows, (r, c), view_id);
    }
    clicked
}

/// Shows the pointing hand over something that reacts to a click.
fn clickable(resp: egui::Response) -> egui::Response {
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A column header; `desc` is Some when the rows are sorted by it.
fn header(ui: &mut Ui, name: &str, desc: Option<bool>) {
    let rect = header_cell(ui);
    ui.add_space(5.0);
    ui.add(egui::Label::new(RichText::new(name).strong()).truncate().selectable(false));
    if let Some(desc) = desc {
        arrow(ui.painter(), pos2(rect.right() - 10.0, rect.center().y), 4.0, if desc { Arrow::Down } else { Arrow::Up }, pal().accent);
    }
}

fn value_cell(ui: &mut Ui, v: &Cell, selected: bool) {
    let rect = ui.max_rect();
    if selected {
        ui.painter().rect_filled(rect, 0.0, pal().sel_bg);
    }
    cell_lines(ui, rect);
    cell_text(ui, v, pal().text);
}

/// Opens cell (r, c) as read-only text, all of it selected so Ctrl+C takes it.
fn open_viewer(ctx: &egui::Context, sel: &mut GridSel, rows: &[Row], (r, c): (usize, usize), view_id: Id) {
    let len = rows.get(r).and_then(|row| row.get(c)).cloned().flatten().unwrap_or_default().chars().count();
    *sel = GridSel { cell: Some((r, c)), viewing: Some((r, c)), ..GridSel::default() };
    let mut state = egui::text_edit::TextEditState::default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(len))));
    state.store(ctx, view_id);
    ctx.memory_mut(|m| m.request_focus(view_id));
}

/// The open cell: a text box over the cell that selects and copies but takes no
/// typing. It closes when it loses the keyboard (a click elsewhere, Escape).
fn viewer(ui: &mut Ui, v: &Cell, sel: &mut GridSel, view_id: Id) {
    let rect = ui.max_rect();
    cell_lines(ui, rect);
    let mut text = v.as_deref().unwrap_or("");
    // Nothing changes the value, but typing would still move the cursor and drop the
    // selection.
    if ui.memory(|m| m.has_focus(view_id)) {
        ui.input_mut(|i| i.events.retain(|e| !is_edit(e)));
    }
    let te = ui.add(egui::TextEdit::singleline(&mut text).id(view_id).desired_width(rect.width() - 2.0).margin(egui::Margin::symmetric(4, 1)));
    if !te.has_focus() {
        sel.viewing = None;
    }
}

/// Input that would edit text, which the read-only cell ignores.
fn is_edit(e: &egui::Event) -> bool {
    use egui::{Event, Key};
    match e {
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
        Event::Key { key, .. } => matches!(key, Key::Backspace | Key::Delete | Key::Tab),
        _ => false,
    }
}

/// Copy menu of cell (r, c); `pick` is the picked rows when the click was inside them.
fn copy_menu(ui: &mut Ui, rows: &[Row], (r, c): (usize, usize), column: &str, pick: Option<std::ops::RangeInclusive<usize>>) {
    let copy = |ui: &mut Ui, label: &str, text: String| {
        if ui.button(label).clicked() {
            ui.ctx().copy_text(text);
            ui.close();
        }
    };
    let row = &rows[r];
    match pick {
        Some(p) => copy(ui, "Copy Rows (tab separated)", rows_text(rows, p)),
        None => {
            copy(ui, "Copy", row.get(c).cloned().flatten().unwrap_or_default());
            copy(ui, "Copy Row (tab separated)", rows_text(rows, r..=r));
        }
    }
    copy(ui, "Copy Column Name", column.to_string());
}

/// When no text field has the keyboard: Ctrl+C copies the picked rows or the selected
/// cell, and Enter / F2 open the selected cell as text.
fn keyboard(ui: &Ui, rs: &ResultSet, sel: &mut GridSel, view_id: Id) {
    if ui.ctx().memory(|m| m.focused().is_some()) {
        return;
    }
    let copy = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C));
    // Taken, or the text box it opens would see the Enter and close again.
    let open = sel.cell.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) || i.consume_key(egui::Modifiers::NONE, egui::Key::F2));
    if copy {
        if let Some(p) = sel.picked() {
            return ui.ctx().copy_text(rows_text(&rs.rows, p));
        }
    }
    let Some((r, c)) = sel.cell.filter(|(r, c)| *r < rs.rows.len() && *c < rs.columns.len()) else { return };
    if copy {
        ui.ctx().copy_text(rs.rows[r][c].clone().unwrap_or_default());
    } else if open {
        open_viewer(ui.ctx(), sel, &rs.rows, (r, c), view_id);
    }
}

#[cfg(test)]
mod ui_tests {
    use eframe::egui::{self, epaint, CursorIcon, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};

    use super::{result_grid, GridSel, Sorting};
    use crate::domain::ResultSet;

    struct Out {
        texts: Vec<(String, Pos2)>,
        copied: Option<String>,
        cursor: CursorIcon,
        sort_click: Option<usize>,
    }

    fn rs() -> ResultSet {
        let rows = (1..=3).map(|i| vec![Some(format!("id{i}")), Some(format!("plate{i}"))]).collect();
        ResultSet { columns: vec!["VehiclesID".into(), "LicensePlate".into()], rows, has_rows: true, ..Default::default() }
    }

    /// Runs the grid for a few frames with `events` in the first.
    fn frames(ctx: &egui::Context, rs: &ResultSet, sel: &mut GridSel, sorting: Sorting, events: Vec<Event>) -> Out {
        let mut events = Some(events);
        let mut out = Out { texts: vec![], copied: None, cursor: CursorIcon::Default, sort_click: None };
        for i in 0..3 {
            let mut events = events.take().unwrap_or_default();
            // The window reports held modifiers on their own, not only with a press.
            let held = events.iter().find_map(|e| match e { Event::PointerButton { modifiers, .. } | Event::Key { modifiers, .. } => Some(*modifiers), _ => None }).unwrap_or_default();
            events.insert(0, Event::ModifiersChanged(held));
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 400.0))), events, ..Default::default() };
            let mut full = ctx.run_ui(input, |ui| {
                out.sort_click = out.sort_click.or(result_grid(ui, "g", rs, sel, sorting));
            });
            full.textures_delta.clear();
            out.copied = out.copied.take().or(full.platform_output.commands.iter().find_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            }));
            if i == 0 {
                out.cursor = full.platform_output.cursor_icon;
            }
            out.texts = full.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
        }
        out
    }

    fn at(out: &Out, text: &str) -> Pos2 {
        out.texts.iter().find(|(s, _)| s == text).unwrap_or_else(|| panic!("no {text} in {:?}", out.texts)).1 + egui::vec2(4.0, 6.0)
    }

    fn click(p: Pos2, modifiers: Modifiers) -> Vec<Event> {
        let b = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers };
        vec![Event::PointerMoved(p), b(true), b(false)]
    }

    fn ctrl_c() -> Vec<Event> {
        vec![Event::Key { key: Key::C, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]
    }

    #[test]
    fn the_gutter_picks_whole_rows_and_ctrl_c_copies_them() {
        let (ctx, rs) = (egui::Context::default(), rs());
        let mut sel = GridSel::default();
        let shown = frames(&ctx, &rs, &mut sel, Sorting::None, vec![]);
        let gutter = |text: &str| egui::pos2(18.0, at(&shown, text).y);
        frames(&ctx, &rs, &mut sel, Sorting::None, click(gutter("id1"), Modifiers::NONE));
        assert_eq!(sel.picked(), Some(0..=0));
        frames(&ctx, &rs, &mut sel, Sorting::None, click(gutter("id3"), Modifiers::SHIFT));
        assert_eq!(sel.picked(), Some(0..=2));
        let out = frames(&ctx, &rs, &mut sel, Sorting::None, ctrl_c());
        assert_eq!(out.copied.as_deref(), Some("id1\tplate1\nid2\tplate2\nid3\tplate3"));
        // A click on a cell leaves only it selected.
        frames(&ctx, &rs, &mut sel, Sorting::None, click(at(&shown, "plate2"), Modifiers::NONE));
        assert_eq!(sel, GridSel { cell: Some((1, 1)), ..GridSel::default() });
    }

    #[test]
    fn a_double_click_opens_the_value_to_copy_but_not_to_change() {
        let (ctx, rs) = (egui::Context::default(), rs());
        let mut sel = GridSel::default();
        let shown = frames(&ctx, &rs, &mut sel, Sorting::None, vec![]);
        let cell = at(&shown, "plate2");
        frames(&ctx, &rs, &mut sel, Sorting::None, click(cell, Modifiers::NONE));
        frames(&ctx, &rs, &mut sel, Sorting::None, click(cell, Modifiers::NONE));
        assert_eq!(sel.viewing, Some((1, 1)));
        frames(&ctx, &rs, &mut sel, Sorting::None, vec![Event::Text("x".into()), Event::Key { key: Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        let out = frames(&ctx, &rs, &mut sel, Sorting::None, vec![Event::Copy]);
        assert_eq!(out.copied.as_deref(), Some("plate2"));
        assert_eq!(rs.rows[1][1].as_deref(), Some("plate2"));
        assert_eq!(sel.viewing, Some((1, 1)));
        frames(&ctx, &rs, &mut sel, Sorting::None, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        assert_eq!(sel.viewing, None);
    }

    #[test]
    fn enter_opens_the_selected_cell() {
        let (ctx, rs) = (egui::Context::default(), rs());
        let mut sel = GridSel { cell: Some((2, 0)), ..GridSel::default() };
        frames(&ctx, &rs, &mut sel, Sorting::None, vec![]);
        frames(&ctx, &rs, &mut sel, Sorting::None, vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        assert_eq!(sel.viewing, Some((2, 0)));
    }

    #[test]
    fn sortable_headers_show_a_hand_and_report_the_click() {
        let (ctx, rs) = (egui::Context::default(), rs());
        let mut sel = GridSel::default();
        let shown = frames(&ctx, &rs, &mut sel, Sorting::ByHeader(None), vec![]);
        let header = at(&shown, "LicensePlate");
        let hover = frames(&ctx, &rs, &mut sel, Sorting::ByHeader(None), vec![Event::PointerMoved(header)]);
        assert_eq!(hover.cursor, CursorIcon::PointingHand);
        let out = frames(&ctx, &rs, &mut sel, Sorting::ByHeader(None), click(header, Modifiers::NONE));
        assert_eq!(out.sort_click, Some(1));
        // A grid the caller doesn't sort keeps the plain arrow on its headers.
        let plain = frames(&ctx, &rs, &mut sel, Sorting::None, vec![Event::PointerMoved(header + egui::vec2(0.0, 1.0))]);
        assert_eq!(plain.cursor, CursorIcon::Default);
    }
}

#[cfg(test)]
mod tests {
    use super::{rows_text, GridSel};

    #[test]
    fn rows_are_picked_one_or_a_run_at_a_time() {
        let mut s = GridSel::default();
        s.pick_cell(1, 2);
        s.pick_rows(3, true);
        assert_eq!((s.picked(), s.cell), (Some(1..=3), Some((3, 2))));
        s.pick_rows(0, true);
        assert_eq!(s.picked(), Some(0..=1));
        s.pick_rows(4, false);
        assert_eq!(s.picked(), Some(4..=4));
        s.pick_all(6);
        assert_eq!(s.picked(), Some(0..=5));
        s.pick_cell(2, 0);
        assert_eq!(s, GridSel { cell: Some((2, 0)), ..GridSel::default() });
    }

    #[test]
    fn picked_rows_copy_as_tab_separated_lines() {
        let rows = vec![vec![Some("1".into()), None], vec![Some("2".into()), Some("b".into())], vec![Some("3".into()), Some("c".into())]];
        assert_eq!(rows_text(&rows, 0..=1), "1\t\n2\tb");
        assert_eq!(rows_text(&rows, 2..=2), "3\tc");
    }
}
