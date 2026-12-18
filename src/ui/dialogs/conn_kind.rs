//! The first step of New Connection: a tile for each kind of server, and a search box.

use eframe::egui::{self, vec2, Align, Layout, RichText, Sense, Ui};

use crate::app::{Act, ConnDialog};
use crate::domain::DbKind;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{kind_color, pal};

const TILE: egui::Vec2 = vec2(112.0, 92.0);
const ICON: f32 = 48.0;

pub(super) fn show(ui: &mut Ui, d: &mut ConnDialog, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Select a connection type:").size(15.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::TextEdit::singleline(&mut d.kind_filter).hint_text("Search").desired_width(160.0));
        });
    });
    ui.add_space(8.0);
    let needle = d.kind_filter.trim().to_lowercase();
    let kinds: Vec<DbKind> = DbKind::ALL.into_iter().filter(|k| k.label().to_lowercase().contains(&needle)).collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for kind in &kinds {
            tile(ui, d, *kind);
        }
    });
    if kinds.is_empty() {
        ui.label(RichText::new("No connection type matches the search.").color(pal().muted));
    }
    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Cancel").clicked() {
                acts.push(Act::CloseConnDialog);
            }
            if ui.add_enabled(kinds.contains(&d.cfg.kind), egui::Button::new(RichText::new("  Next  ").strong())).clicked() {
                d.choosing_kind = false;
            }
        });
    });
}

/// One kind: its icon over its name. A click picks it, a double-click goes on to the form.
fn tile(ui: &mut Ui, d: &mut ConnDialog, kind: DbKind) {
    let (rect, resp) = ui.allocate_exact_size(TILE, Sense::click());
    let picked = d.cfg.kind == kind;
    let fill = if picked { pal().sel_bg } else if resp.hovered() { pal().hover_bg } else { egui::Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, 4.0, fill);
    let icon = egui::Rect::from_center_size(rect.center_top() + vec2(0.0, 10.0 + ICON / 2.0), vec2(ICON, ICON));
    icons::paint(ui.painter(), icon, Icon::Conn { color: kind_color(kind), open: true });
    let font = egui::FontId::proportional(13.0);
    ui.painter().text(rect.center_bottom() - vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, kind.label(), font, pal().text);
    if resp.clicked() || resp.double_clicked() {
        d.cfg.set_kind(kind);
    }
    if resp.double_clicked() {
        d.choosing_kind = false;
    }
}
