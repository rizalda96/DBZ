//! PostgreSQL's Extensions page: what the server can install on the left, what the new
//! database gets on the right, `>` and `<` (or a double-click) to move one across.

use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense, Ui};

use crate::domain::{DbChoices, Extension, PgDatabase};
use crate::ui::theme::pal;

const LIST_WIDTH: f32 = 350.0;
const ROW_HEIGHT: f32 = 22.0;
/// Where the Version column starts, from a row's right edge.
const VERSION_FROM_RIGHT: f32 = 80.0;
/// Space taken above the lists by their titles and headers.
const HEADS: f32 = 52.0;

pub(super) fn show(ui: &mut Ui, pg: &mut PgDatabase, lists: &DbChoices, pick: &mut Option<String>) {
    let height = (ui.available_height() - HEADS).max(ROW_HEIGHT * 4.0);
    let available: Vec<&Extension> = lists.available_extensions(&pg.extensions).collect();
    let installed: Vec<&Extension> = pg.extensions.iter().collect();
    let mut moved: Option<Extension> = None;
    ui.horizontal_top(|ui| {
        moved = list(ui, ("Available", height), &available, pick);
        let can_add = available.iter().any(|e| Some(&e.name) == pick.as_ref());
        let can_remove = installed.iter().any(|e| Some(&e.name) == pick.as_ref());
        let chosen = |list: &[&Extension]| list.iter().find(|e| Some(&e.name) == pick.as_ref()).map(|e| (*e).clone());
        ui.vertical(|ui| {
            ui.add_space(height / 2.0);
            if ui.add_enabled(can_add, egui::Button::new(" > ")).on_hover_text("Install in the new database").clicked() {
                moved = chosen(&available);
            }
            ui.add_space(8.0);
            if ui.add_enabled(can_remove, egui::Button::new(" < ")).on_hover_text("Don't install").clicked() {
                moved = chosen(&installed);
            }
        });
        if let Some(e) = list(ui, ("Installed", height), &installed, pick) {
            moved = Some(e);
        }
    });
    if let Some(e) = moved {
        pg.toggle_extension(&e);
    }
}

/// A titled two-column list; clicking picks a row, a double-click returns it to move.
fn list(ui: &mut Ui, (title, height): (&str, f32), items: &[&Extension], pick: &mut Option<String>) -> Option<Extension> {
    let mut moved = None;
    ui.vertical(|ui| {
        ui.set_width(LIST_WIDTH);
        ui.label(title);
        header(ui);
        egui::ScrollArea::vertical().id_salt(("newdb_ext", title)).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for e in items {
                let resp = row(ui, e, pick.as_deref() == Some(e.name.as_str()));
                if resp.clicked() {
                    *pick = Some(e.name.clone());
                }
                if resp.double_clicked() {
                    moved = Some((*e).clone());
                }
            }
            if items.is_empty() {
                ui.label(RichText::new("  None").color(pal().muted));
            }
        });
    });
    moved
}

fn header(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(LIST_WIDTH, ROW_HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal().header_bg);
    columns(ui, rect, ("Name", "Version"), pal().text_dim);
}

fn row(ui: &mut Ui, e: &Extension, picked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if picked {
        ui.painter().rect_filled(rect, 0.0, pal().sel_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, pal().hover_bg);
    }
    columns(ui, rect, (&e.name, &e.version), pal().text);
    if e.comment.is_empty() {
        resp
    } else {
        resp.on_hover_text(&e.comment)
    }
}

/// Name on the left, version in the right column, each clipped to its column.
fn columns(ui: &Ui, rect: Rect, (name, version): (&str, &str), color: egui::Color32) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let split = rect.right() - VERSION_FROM_RIGHT;
    let name_clip = Rect::from_min_max(rect.min, pos2(split - 4.0, rect.bottom()));
    ui.painter().with_clip_rect(name_clip).text(pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, name, font.clone(), color);
    ui.painter().with_clip_rect(rect).text(pos2(split + 6.0, rect.center().y), Align2::LEFT_CENTER, version, font, color);
}
