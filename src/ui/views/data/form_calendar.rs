//! The calendar beside a date field in the form view: a month of days to pick from,
//! with the month before and after, and Today.

use eframe::egui::{self, vec2, Id, RichText, Ui};

use super::form_fields::{add_months, days_in_month, first_weekday, with_day, Day, FieldKind};
use crate::shared::now_string;
use crate::ui::theme::pal;

const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAY_SIZE: f32 = 28.0;

/// The 📅 button and its calendar; the field's new text when a day is picked.
pub(super) fn calendar_button(ui: &mut Ui, id: Id, value: &str, kind: &FieldKind) -> Option<String> {
    let resp = ui.button("📅").on_hover_text("Pick a date");
    let month_id = id.with("calendar_month");
    if resp.clicked() {
        // Opens on the value's month, else this month.
        let day = Day::parse(value).or_else(today).map(|d| (d.year, d.month));
        ui.data_mut(|d| d.insert_temp(month_id, day));
    }
    let mut picked = None;
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let shown = ui.data(|d| d.get_temp::<Option<(i32, u32)>>(month_id)).flatten().or_else(|| today().map(|d| (d.year, d.month)));
        let Some((year, month)) = shown else { return };
        let (year, month) = month_bar(ui, year, month);
        ui.data_mut(|d| d.insert_temp(month_id, Some((year, month))));
        let current = Day::parse(value);
        if let Some(day) = days(ui, year, month, current) {
            picked = Some(with_day(value, day, kind));
            ui.close();
        }
        ui.separator();
        if ui.button("Today").clicked() {
            picked = today().map(|d| with_day(value, d, kind));
            ui.close();
        }
    });
    picked
}

/// `‹  June 2026  ›`; returns the month to show.
fn month_bar(ui: &mut Ui, year: i32, month: u32) -> (i32, u32) {
    let mut shown = (year, month);
    ui.horizontal(|ui| {
        if ui.small_button("‹").on_hover_text("Month before").clicked() {
            shown = add_months(year, month, -1);
        }
        let title = format!("{} {}", MONTHS[month as usize - 1], year);
        ui.add_sized(vec2(DAY_SIZE * 7.0 - 60.0, 20.0), egui::Label::new(RichText::new(title).strong()));
        if ui.small_button("›").on_hover_text("Month after").clicked() {
            shown = add_months(year, month, 1);
        }
    });
    shown
}

/// The month's days under their weekdays, the current one highlighted; the day clicked.
fn days(ui: &mut Ui, year: i32, month: u32, current: Option<Day>) -> Option<Day> {
    let mut clicked = None;
    egui::Grid::new(("calendar", year, month)).spacing(vec2(2.0, 2.0)).show(ui, |ui| {
        for w in WEEKDAYS {
            ui.add_sized(vec2(DAY_SIZE, 18.0), egui::Label::new(RichText::new(w).size(11.0).color(pal().muted)));
        }
        ui.end_row();
        let lead = first_weekday(year, month);
        for _ in 0..lead {
            ui.add_sized(vec2(DAY_SIZE, DAY_SIZE), egui::Label::new(""));
        }
        for n in 1..=days_in_month(year, month) {
            let day = Day { year, month, day: n };
            if ui.add_sized(vec2(DAY_SIZE, DAY_SIZE), egui::Button::selectable(current == Some(day), n.to_string())).clicked() {
                clicked = Some(day);
            }
            if (lead + n).is_multiple_of(7) {
                ui.end_row();
            }
        }
    });
    clicked
}

/// This computer's date.
fn today() -> Option<Day> {
    Day::parse(&now_string())
}
