//! The Server Monitor tab: a Log page with what happens on the server, Live (read from
//! what the server shows, from the moment the tab opens) or recorded by the server
//! itself; and a Sessions page with the sessions and what each runs. A selected row's
//! statement opens under the list in a SQL editor that runs like a query tab.

mod detail;
mod log_state;
mod log_view;
mod sessions;
mod state;

pub use log_state::RecState;
pub use state::MonitorTab;

use eframe::egui::Ui;

use crate::app::Act;
use crate::ui::widgets::page_strip;

pub fn monitor_view(ui: &mut Ui, t: &mut MonitorTab, acts: &mut Vec<Act>) {
    ui.add_space(4.0);
    page_strip(ui, &mut t.page, &["Log", "Sessions"]);
    if t.page == 0 {
        log_view::toolbar(ui, t, acts);
    } else {
        sessions::toolbar(ui, t);
    }
    if t.follow_selection() {
        detail::panel(ui, t, acts);
    }
    if t.page == 0 {
        log_view::grid(ui, t);
    } else {
        sessions::grid(ui, t);
    }
}
