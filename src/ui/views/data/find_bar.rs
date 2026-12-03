//! The find bar under the data tab's toolbar (Ctrl+F): Enter / Shift+Enter step
//! through the matching cells of the loaded page, Escape closes it.

use eframe::egui::{self, Key, RichText, Ui};

use super::DataTab;
use crate::ui::icons::Icon;
use crate::ui::panes::{search_hint, SearchBox};
use crate::ui::theme::pal;
use crate::ui::widgets::icon_btn;

pub(super) fn show(ui: &mut Ui, t: &mut DataTab) {
    t.refresh_find();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let hint = search_hint(ui.ctx(), "Find in this page");
        let resp = ui.add(egui::TextEdit::singleline(&mut t.find.text).id(SearchBox::Data(t.id).id()).hint_text(hint).desired_width(240.0));
        if resp.changed() {
            t.find_first();
        }
        let (enter, esc, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape), i.modifiers.shift));
        if resp.lost_focus() && esc {
            t.find.close();
            return;
        }
        if resp.lost_focus() && enter {
            t.find_step(shift);
            resp.request_focus();
        }
        let any = t.find.has_hits();
        if icon_btn(ui, Icon::MoveUp, "Previous match (Shift+Enter)", any).clicked() {
            t.find_step(true);
        }
        if icon_btn(ui, Icon::MoveDown, "Next match (Enter)", any).clicked() {
            t.find_step(false);
        }
        let color = if any || t.find.text.is_empty() { pal().muted } else { pal().err };
        ui.add_space(6.0);
        ui.label(RichText::new(t.find_status()).color(color));
        if icon_btn(ui, Icon::Discard, "Close (Esc)", true).clicked() {
            t.find.close();
        }
    });
}
