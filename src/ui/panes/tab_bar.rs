//! The tab strip above the work area.

use eframe::egui::{self, pos2, vec2, CursorIcon, FontId, PointerButton, Rect, Response, Sense, Stroke, Ui};

use crate::app::{Act, Workspace};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::pal;
use crate::ui::widgets::{context_menu, menu_item};

const FONT_SIZE: f32 = 12.5;

struct TabInfo {
    index: usize,
    title: String,
    icon: Icon,
    id: u64,
}

pub fn tab_bar(ui: &mut Ui, ws: &Workspace, acts: &mut Vec<Act>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal().tab_strip);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, pal().border));
    let objects = TabInfo { index: 0, title: "Objects".into(), icon: Icon::Folder, id: 0 };
    let ids: Vec<u64> = ws.tabs.iter().map(|t| t.id()).collect();
    let tabs = ws.tabs.iter().enumerate().map(|(i, t)| TabInfo { index: i + 1, title: t.title(&ws.conns), icon: t.icon(), id: t.id() });
    let max_w = ((rect.width() - 8.0) / (ws.tabs.len() + 1) as f32).clamp(90.0, 280.0);
    let mut x = rect.left() + 4.0;
    let mut laid = vec![];
    for tab in std::iter::once(objects).chain(tabs) {
        let galley = ui.painter().layout_no_wrap(tab.title.clone(), FontId::proportional(FONT_SIZE), pal().text);
        let w = (galley.size().x + if tab.index == 0 { 40.0 } else { 58.0 }).min(max_w);
        if x + w > rect.right() {
            break;
        }
        laid.push((tab, Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(w, rect.height() - 4.0))));
        x += w + 2.0;
    }
    let centers: Vec<(usize, f32)> = laid.iter().map(|(t, r)| (t.index, r.center().x)).collect();
    for (tab, tr) in &laid {
        let resp = draw_tab(ui, *tr, tab, ws.active == tab.index, acts);
        if resp.dragged_by(PointerButton::Primary) {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(to) = resp.interact_pointer_pos().and_then(|p| drop_slot(&centers, tab.index, p.x)) {
                acts.push(Act::MoveTab(tab.index, to));
            }
            continue;
        }
        context_menu(&resp.on_hover_text(&tab.title), |ui| tab_menu(ui, tab, &ids, acts));
    }
}

/// Where the work tab at `from` goes while dragged with the pointer at `x`: past every
/// neighbour whose middle the pointer crossed. `centers` are the shown tabs in order,
/// Objects (index 0) first, which nothing passes.
fn drop_slot(centers: &[(usize, f32)], from: usize, x: f32) -> Option<usize> {
    let pos = centers.iter().position(|&(i, _)| i == from).filter(|&p| p > 0)?;
    let right = centers[pos + 1..].iter().take_while(|&&(_, c)| x > c).last();
    let left = centers[1..pos].iter().rev().take_while(|&&(_, c)| x < c).last();
    right.or(left).map(|&(i, _)| i)
}

/// Right-click on a tab: Close, Close Others, Close Tabs to the Right, Close All.
/// `ids` are the work tabs in order; the Objects tab only offers Close All.
fn tab_menu(ui: &mut Ui, tab: &TabInfo, ids: &[u64], acts: &mut Vec<Act>) {
    let at = tab.index.saturating_sub(1);
    if tab.index > 0 {
        menu_item(ui, acts, "Close", Act::CloseTab(tab.index));
        let others: Vec<u64> = ids.iter().copied().filter(|id| *id != tab.id).collect();
        close_item(ui, acts, "Close Others", others);
        close_item(ui, acts, "Close Tabs to the Right", ids[at + 1..].to_vec());
        ui.separator();
    }
    close_item(ui, acts, "Close All", ids.to_vec());
}

/// A menu entry closing `ids`; greyed out when there is nothing to close.
fn close_item(ui: &mut Ui, acts: &mut Vec<Act>, label: &str, ids: Vec<u64>) {
    if ui.add_enabled(!ids.is_empty(), egui::Button::new(label)).clicked() {
        acts.push(Act::CloseTabs(ids));
        ui.close();
    }
}

/// Paints one tab and handles its clicks; returns its response for the context menu and
/// for dragging. Work tabs can be dragged; picking one up brings it to the front.
fn draw_tab(ui: &mut Ui, tr: Rect, tab: &TabInfo, active: bool, acts: &mut Vec<Act>) -> Response {
    let sense = if tab.index == 0 { Sense::click() } else { Sense::click_and_drag() };
    let resp = ui.interact(tr, ui.scope_id().with(("tab", tab.id)), sense);
    let p = ui.painter().with_clip_rect(tr);
    let fill = if active { pal().surface } else if resp.hovered() { pal().tab_hover } else { pal().tab_inactive };
    p.rect_filled(tr, egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, fill);
    if active {
        p.rect_filled(Rect::from_min_size(tr.min, vec2(tr.width(), 2.5)), 0.0, pal().accent);
    }
    icons::paint(&p, Rect::from_center_size(pos2(tr.left() + 15.0, tr.center().y), vec2(15.0, 15.0)), tab.icon);
    let text_clip = Rect::from_min_max(tr.min, pos2(tr.right() - if tab.index == 0 { 4.0 } else { 26.0 }, tr.bottom()));
    let color = if active { pal().text } else { pal().text_dim };
    ui.painter().with_clip_rect(text_clip).text(pos2(tr.left() + 28.0, tr.center().y), egui::Align2::LEFT_CENTER, &tab.title, FontId::proportional(FONT_SIZE), color);
    let closed = tab.index > 0 && close_button(&p, tr, &resp, active);
    if closed {
        acts.push(Act::CloseTab(tab.index));
    } else if resp.clicked() || (resp.drag_started_by(PointerButton::Primary) && !active) {
        acts.push(Act::Activate(tab.index));
    }
    resp
}

/// The "×" of a work tab; true when the tab should close (× click or middle click).
fn close_button(p: &egui::Painter, tr: Rect, resp: &Response, active: bool) -> bool {
    let cr = Rect::from_center_size(pos2(tr.right() - 13.0, tr.center().y), vec2(16.0, 16.0));
    let hover_close = resp.hover_pos().is_some_and(|pos| cr.contains(pos));
    if hover_close {
        p.rect_filled(cr, 3.0, pal().tab_close_hover);
    }
    if active || resp.hovered() {
        p.text(cr.center(), egui::Align2::CENTER_CENTER, "×", FontId::proportional(15.0), pal().muted);
    }
    (resp.clicked() && hover_close) || resp.middle_clicked()
}

#[cfg(test)]
mod tests {
    use super::drop_slot;

    /// Objects, then work tabs 1..=3 with their middles at 150, 250 and 350.
    const CENTERS: [(usize, f32); 4] = [(0, 40.0), (1, 150.0), (2, 250.0), (3, 350.0)];

    #[test]
    fn a_tab_passes_the_middles_it_is_dragged_over() {
        assert_eq!(drop_slot(&CENTERS, 1, 200.0), None);
        assert_eq!(drop_slot(&CENTERS, 1, 260.0), Some(2));
        assert_eq!(drop_slot(&CENTERS, 1, 900.0), Some(3));
        assert_eq!(drop_slot(&CENTERS, 3, 240.0), Some(2));
        assert_eq!(drop_slot(&CENTERS, 3, 140.0), Some(1));
    }

    #[test]
    fn nothing_moves_past_or_moves_the_objects_tab() {
        assert_eq!(drop_slot(&CENTERS, 2, 0.0), Some(1));
        assert_eq!(drop_slot(&CENTERS, 1, 0.0), None);
        assert_eq!(drop_slot(&CENTERS, 0, 300.0), None);
    }
}
