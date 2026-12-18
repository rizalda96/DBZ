//! Data tab bottom bar. Top row: add/delete/apply/discard/refresh, then paging and the
//! page size on the right (record steps in the form view), and the grid / form switch. Bottom row: the last SQL, the record counter and when the
//! rows were last refreshed.

use std::time::Duration;

use eframe::egui::{self, vec2, Align, Layout, RichText, Stroke, Ui};

use super::form_state::RecordMove;
use super::state::PAGE_SIZES;
use super::{reload, DataTab};
use crate::app::Act;
use crate::ui::icons::Icon;
use crate::ui::theme::pal;
use crate::ui::widgets::{icon_btn, menu_style, toolbar_frame};
use crate::worker::{Purpose, Req};

const HEIGHT: f32 = 54.0;
const BUTTON_ROW: f32 = 26.0;
const STATUS_ROW: f32 = 18.0;
const PAGE_BOX_WIDTH: f32 = 34.0;
/// How often "Last Refresh" is redrawn while nothing else happens.
const REFRESH_TICK: Duration = Duration::from_secs(30);

pub(super) fn show(ui: &mut Ui, t: &mut DataTab, editable: bool, save_key: bool, acts: &mut Vec<Act>) {
    egui::Panel::bottom(("dbar", t.id)).exact_size(HEIGHT).frame(toolbar_frame().stroke(Stroke::new(1.0, pal().border))).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 2.0);
        row(ui, BUTTON_ROW, |ui| {
            record_buttons(ui, t, editable, save_key, acts);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                view_buttons(ui, t);
                ui.add_space(8.0);
                if t.form {
                    record_steps(ui, t, acts);
                } else {
                    paging(ui, t, acts);
                }
            });
        });
        row(ui, STATUS_ROW, |ui| status(ui, t));
    });
    if t.refreshed.is_some() {
        ui.ctx().request_repaint_after(REFRESH_TICK);
    }
}

/// A full-width row `height` tall, its items centered on it.
fn row(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), Layout::left_to_right(Align::Center), add);
}

fn record_buttons(ui: &mut Ui, t: &mut DataTab, editable: bool, save_key: bool, acts: &mut Vec<Act>) {
    if icon_btn(ui, Icon::Add, "Add record", editable).clicked() {
        t.add_row();
    }
    let targets = t.target_rows();
    let tip = if targets.len() > 1 { "Delete the selected records" } else { "Delete record" };
    if icon_btn(ui, Icon::Minus, tip, editable && !targets.is_empty()).clicked() {
        t.delete_rows(&targets, true);
    }
    let dirty = t.dirty();
    // What is being typed counts: it is stored first.
    let pending = dirty || t.editing.is_some();
    let apply = icon_btn(ui, Icon::Check, "Apply changes (Ctrl+S)", pending && !t.saving).clicked();
    if apply || (save_key && pending) {
        save(t, acts);
    }
    if icon_btn(ui, Icon::Discard, "Discard changes", dirty).clicked() {
        t.discard_changes();
    }
    if icon_btn(ui, Icon::Refresh, "Refresh (F5)", !t.loading).clicked() {
        reload(t, acts);
    }
}

fn save(t: &mut DataTab, acts: &mut Vec<Act>) {
    // A value its column can't hold was refused; say so instead of saving without it.
    if !t.commit_edit() {
        return;
    }
    t.take_keys = !t.form;
    let stmts = t.change_statements();
    if stmts.is_empty() {
        return;
    }
    t.saving = true;
    acts.push(Act::Send(t.cid, Req::Exec { tab: t.id, db: t.db.clone(), stmts, purpose: Purpose::SaveData }));
}

/// Grid view and form view, the shown one highlighted (right to left: form, then grid).
fn view_buttons(ui: &mut Ui, t: &mut DataTab) {
    for (form, icon, tip) in [(true, Icon::FormView, "Form view: one record at a time"), (false, Icon::GridView, "Grid view")] {
        let resp = icon_btn(ui, icon, tip, true);
        if t.form == form {
            ui.painter().rect_stroke(resp.rect.shrink(1.0), 3.0, Stroke::new(1.0, pal().accent), egui::StrokeKind::Inside);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && t.form != form {
            t.set_form(form);
        }
    }
}

/// The form's `⤒  ↑  ↓  ⤓`, laid out right to left; past the page's ends they turn it.
fn record_steps(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    let steps = [(RecordMove::Last, Icon::ToBottom, "Last record"), (RecordMove::Next, Icon::MoveDown, "Next record"), (RecordMove::Prev, Icon::MoveUp, "Previous record"), (RecordMove::First, Icon::ToTop, "First record")];
    for (m, icon, tip) in steps {
        if icon_btn(ui, icon, tip, t.can_step(m)).clicked() && t.step_record(m) {
            reload(t, acts);
        }
    }
}

/// `|<  <  [page]  >  >|  ⚙`, laid out right to left.
fn paging(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    page_size_menu(ui, t, acts);
    ui.add_space(4.0);
    let (page, pages) = t.pages();
    let mut target = None;
    if icon_btn(ui, Icon::Last, "Last page", page < pages).clicked() {
        target = Some(pages);
    }
    if icon_btn(ui, Icon::Next, "Next page", page < pages).clicked() {
        target = Some(page + 1);
    }
    if let Some(n) = page_box(ui, t, page, pages) {
        target = Some(n);
    }
    if icon_btn(ui, Icon::Prev, "Previous page", page > 1).clicked() {
        target = Some(page - 1);
    }
    if icon_btn(ui, Icon::First, "First page", page > 1).clicked() {
        target = Some(1);
    }
    if let Some(n) = target {
        t.go_to_page(n);
        if t.pages().0 != page {
            reload(t, acts);
        }
    }
}

/// The current page, typed over to jump: Enter goes there.
fn page_box(ui: &mut Ui, t: &mut DataTab, page: usize, pages: usize) -> Option<usize> {
    let id = ui.make_persistent_id(("dpage", t.id));
    if !ui.memory(|m| m.has_focus(id)) {
        t.page_text = page.to_string();
    }
    let edit = egui::TextEdit::singleline(&mut t.page_text).id(id).desired_width(PAGE_BOX_WIDTH).align(egui::Align2::CENTER_CENTER);
    let resp = ui.add(edit).on_hover_text(format!("Page {} of {}. Type a page and press Enter", page, pages));
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enter {
        t.page_text.trim().parse().ok()
    } else {
        None
    }
}

/// The gear: how many records a page shows.
fn page_size_menu(ui: &mut Ui, t: &mut DataTab, acts: &mut Vec<Act>) {
    let resp = icon_btn(ui, Icon::Settings, "Records per page", true);
    egui::Popup::menu(&resp).style(menu_style).show(|ui| {
        ui.label(RichText::new("Records per page").color(pal().text_dim));
        for n in PAGE_SIZES {
            if ui.selectable_label(t.limit == n, n.to_string()).clicked() {
                if t.limit != n {
                    t.set_page_size(n);
                    reload(t, acts);
                }
                ui.close();
            }
        }
    });
}

/// On the left what the keys do now or the last change did, else the last SQL; on the
/// right the record counter and the refresh time.
fn status(ui: &mut Ui, t: &DataTab) {
    let small = |text: String| RichText::new(text).size(11.5).color(pal().muted);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(4.0);
        ui.label(small(t.refresh_text()));
        ui.add_space(24.0);
        ui.label(small(t.record_text()));
        ui.add_space(24.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(4.0);
            let text = match t.edit_hint().or_else(|| t.notice.clone()) {
                Some(note) => small(note).color(pal().accent),
                None => small(t.last_sql.clone()).monospace(),
            };
            ui.add(egui::Label::new(text).truncate());
        });
    });
}
