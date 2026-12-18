//! The calendar and clock of date and time fields, beside the field in the form view and
//! under the cell in the grid: a month of days to pick from, the time, and Today or Now.

use eframe::egui::{self, vec2, Id, RichText, Ui};

use super::field_values::{with_clock, Clock};
use super::form_fields::{add_months, days_in_month, first_weekday, with_day, Day, FieldKind};
use crate::shared::fmt_local;
use crate::ui::theme::pal;

const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAY_SIZE: f32 = 28.0;
const CLOCK_LABEL: f32 = 52.0;

/// What was picked: the field's new text, and whether that says it all (a date) or the
/// time may still follow.
pub(super) struct Picked {
    pub text: String,
    pub done: bool,
}

/// The 📅 button and its calendar; the field's new text when a day or time is picked.
pub(super) fn calendar_button(ui: &mut Ui, id: Id, value: &str, kind: &FieldKind) -> Option<String> {
    let resp = ui.button("📅").on_hover_text("Pick a date");
    let month_id = id.with("calendar_month");
    if resp.clicked() {
        show_month_of(ui, month_id, value);
    }
    let popup = egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let picked = date_picker(ui, month_id, value, kind);
        if picked.as_ref().is_some_and(|p| p.done) {
            ui.close();
        }
        picked
    });
    popup.and_then(|p| p.inner).map(|p| p.text)
}

/// Turns the calendar kept under `month_id` to the value's month, else this month.
pub(super) fn show_month_of(ui: &Ui, month_id: Id, value: &str) {
    let shown = Day::parse(value).or_else(today).map(|d| (d.year, d.month));
    ui.data_mut(|d| d.insert_temp(month_id, shown));
}

/// The month's days, the clock, and Today / Now, as the kind needs them.
pub(super) fn date_picker(ui: &mut Ui, month_id: Id, value: &str, kind: &FieldKind) -> Option<Picked> {
    let day = if *kind == FieldKind::Time { None } else { calendar(ui, month_id, value) };
    let mut text = day.map(|d| with_day(value, d, kind));
    if *kind != FieldKind::Date {
        text = text.or(clock(ui, value, kind));
    }
    ui.separator();
    let label = if *kind == FieldKind::Date { "Today" } else { "Now" };
    if ui.button(label).clicked() {
        text = now(kind);
    }
    text.map(|text| Picked { text, done: *kind == FieldKind::Date })
}

/// A month to pick a day from.
fn calendar(ui: &mut Ui, month_id: Id, value: &str) -> Option<Day> {
    let shown = ui.data(|d| d.get_temp::<Option<(i32, u32)>>(month_id)).flatten().or_else(|| today().map(|d| (d.year, d.month)));
    let (year, month) = shown?;
    let (year, month) = month_bar(ui, year, month);
    ui.data_mut(|d| d.insert_temp(month_id, Some((year, month))));
    days(ui, year, month, Day::parse(value))
}

/// Hour, minute and second sliders; none for a MySQL duration past a day.
fn clock(ui: &mut Ui, value: &str, kind: &FieldKind) -> Option<String> {
    let mut clock = Clock::of(value, kind);
    if !clock.in_a_day() {
        return None;
    }
    let mut changed = false;
    for (label, part, max) in [("Hour", &mut clock.hour, 23), ("Minute", &mut clock.minute, 59), ("Second", &mut clock.second, 59)] {
        ui.horizontal(|ui| {
            ui.add_sized(vec2(CLOCK_LABEL, 18.0), egui::Label::new(RichText::new(label).color(pal().text_dim)));
            changed |= ui.add(egui::Slider::new(&mut *part, 0..=max).show_value(false)).changed();
            ui.label(format!("{:02}", part));
        });
    }
    changed.then(|| with_clock(value, clock, kind, today()))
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
    Day::parse(&local_now())
}

/// This computer's date, time or both, as `kind` takes it.
fn now(kind: &FieldKind) -> Option<String> {
    let now = local_now();
    match kind {
        FieldKind::Date => today().map(Day::text),
        FieldKind::Time => now.get(11..).map(str::to_string),
        _ => Some(now),
    }
}

fn local_now() -> String {
    fmt_local(std::time::SystemTime::now())
}
