//! The eframe entry points: lays out the panes each frame and runs the collected acts.

use eframe::egui::{self, Rect, Stroke, Ui};

use super::{Act, Dbz, Section, Tab};
use crate::ui::splash::{show_splash, splash_frame};
use crate::ui::theme::{self, pal};
use crate::ui::panes::SearchBox;
use crate::ui::{dialogs, panes, views};

impl eframe::App for Dbz {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    /// Closing with unsaved queries open keeps them for the Recovery dialog.
    /// Recordings still on are stopped, so the server does not go on logging.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.autosave_now();
        self.stop_recordings_before_exit();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        theme::sync(&ctx);
        let mut acts: Vec<Act> = vec![];
        if !self.dialogs.any_open() {
            self.shortcuts(&ctx, &mut acts);
        }
        self.layout(ui, &mut acts);
        dialogs::show(&ctx, &mut self.dialogs, &self.ws, &mut acts);
        self.splash_step(&ctx);
        for a in acts {
            self.do_act(a);
        }
        self.monitor_step(&ctx);
        self.recording_step(&ctx);
        self.screenshot_step(&ctx);
        self.autosave_step(&ctx);
        if self.ai.busy.is_some() {
            // Keeps the loading indicator's seconds moving.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

impl Dbz {
    /// Draws the splash over the app while it lasts; the app loads underneath.
    fn splash_step(&mut self, ctx: &egui::Context) {
        let Some(frame) = self.splash.and_then(|start| splash_frame(start.elapsed())) else {
            self.splash = None;
            return;
        };
        if show_splash(ctx, frame) {
            self.splash = None;
        }
        ctx.request_repaint();
    }
}

fn bordered(fill: egui::Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, pal().border))
}

impl Dbz {
    fn layout(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let (ws, prefs) = (&self.ws, &mut self.panes);
        egui::Panel::top("menu")
            .frame(egui::Frame::new().fill(pal().surface).inner_margin(egui::Margin::symmetric(6, 2)))
            .show(ui, |ui| panes::menu_bar(ui, ws, prefs, self.settings.theme, acts));
        let ai = (self.ai.open, self.ai.busy.is_some());
        egui::Panel::top("ribbon").frame(bordered(pal().ribbon_bg).inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| panes::ribbon(ui, ws, ai, acts));
        egui::Panel::bottom("status")
            .exact_size(26.0)
            .frame(bordered(pal().header_bg).inner_margin(egui::Margin::symmetric(6, 0)))
            .show(ui, |ui| panes::status_bar(ui, ws, &self.status));
        let nav = egui::Panel::left("nav")
            .resizable(true)
            .default_size(260.0)
            .min_size(170.0)
            .frame(bordered(pal().surface))
            .show(ui, |ui| panes::nav(ui, ws, &mut prefs.tree_filter, acts))
            .response
            .rect;
        if self.ai.open {
            let can_start = self.ai.target.is_some() || ws.sel.conn_db().is_some();
            let chat = &mut self.ai;
            let model = self.settings.ai.current_model();
            egui::Panel::right("ai")
                .resizable(true)
                .default_size(360.0)
                .min_size(260.0)
                .frame(bordered(pal().surface).inner_margin(egui::Margin::same(6)))
                .show(ui, |ui| panes::ai_chat(ui, chat, (can_start, model), acts));
        }
        if prefs.show_info {
            egui::Panel::right("info")
                .resizable(true)
                .default_size(270.0)
                .min_size(180.0)
                .frame(bordered(pal().surface))
                .show(ui, |ui| panes::info(ui, ws, prefs, acts));
        } else {
            egui::Panel::right("info_strip").exact_size(30.0).resizable(false).frame(bordered(pal().header_bg)).show(ui, |ui| panes::info_strip(ui, prefs));
        }
        let work = egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().surface)).show(ui, |ui| self.work_area(ui, acts)).response.rect;
        self.note_section(ui.ctx(), nav, work);
    }

    /// Remembers whether the last mouse press landed in the tree or the work area, for
    /// Ctrl+F. Presses in a popup or menu (drawn above the panels) don't count.
    fn note_section(&mut self, ctx: &egui::Context, nav: Rect, work: Rect) {
        let Some(pos) = ctx.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed())) else { return };
        if ctx.layer_id_at(pos).is_some_and(|l| l.order != egui::Order::Background) {
            return;
        }
        if nav.contains(pos) {
            self.panes.section = Section::Nav;
        } else if work.contains(pos) {
            self.panes.section = Section::Work;
        }
    }

    /// The tab strip and the active tab.
    fn work_area(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        panes::tab_bar(ui, &self.ws, acts);
        if self.ws.active == 0 {
            return panes::objects(ui, &self.ws, &mut self.panes.obj_filter, acts);
        }
        let ws = &mut self.ws;
        let Some(tab) = ws.tabs.get_mut(ws.active - 1) else { return };
        match tab {
            Tab::Query(t) => views::query_view(ui, t, &ws.conns, acts),
            Tab::Data(t) => views::data_view(ui, t, acts),
            Tab::Design(t) => views::design_view(ui, t, acts),
            Tab::MatView(t) => views::matview_view(ui, t, acts),
            Tab::View(t) => views::view_def_view(ui, t, acts),
            Tab::Monitor(t) => views::monitor_view(ui, t, acts),
        }
    }

    /// Ctrl+F searches the section the mouse last pressed in, the work area by default:
    /// the object list on the Objects tab, the loaded rows on a data tab. Other tabs
    /// have no search box of their own, so it falls back to the tree.
    fn search_shortcut(&mut self, ctx: &egui::Context) {
        if !panes::search_pressed(ctx) {
            return;
        }
        let tree = (SearchBox::Tree, &self.panes.tree_filter);
        if self.panes.section == Section::Nav {
            return panes::focus_search(ctx, tree.0, tree.1);
        }
        if self.ws.active == 0 {
            return panes::focus_search(ctx, SearchBox::Objects, &self.panes.obj_filter);
        }
        match self.ws.tabs.get_mut(self.ws.active - 1) {
            Some(Tab::Data(d)) => {
                d.find.open = true;
                panes::focus_search(ctx, SearchBox::Data(d.id), &d.find.text);
            }
            _ => panes::focus_search(ctx, tree.0, tree.1),
        }
    }

    /// Ctrl+Q new query, Ctrl+W close tab, F5 refresh (or reload the data tab or the
    /// server monitor), Ctrl+F search.
    fn shortcuts(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        self.search_shortcut(ctx);
        let (q, w, f5) = ctx.input_mut(|i| {
            (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q), i.consume_key(egui::Modifiers::COMMAND, egui::Key::W), i.consume_key(egui::Modifiers::NONE, egui::Key::F5))
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::A)) {
            acts.push(Act::AiToggle);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::I)) {
            self.panes.show_info = !self.panes.show_info;
        }
        if let (true, Some(cid)) = (q, self.ws.query_target()) {
            acts.push(Act::NewQuery(cid, self.ws.sel.db.clone().unwrap_or_default(), String::new()));
        }
        if w && self.ws.active > 0 {
            acts.push(Act::CloseTab(self.ws.active));
        }
        if !f5 {
            return;
        }
        let active = self.ws.active;
        match active.checked_sub(1).and_then(|i| self.ws.tabs.get_mut(i)) {
            Some(Tab::Data(d)) => acts.push(Act::Send(d.cid, d.reload_req())),
            Some(Tab::Monitor(m)) => m.refresh_now(),
            _ => acts.extend(self.ws.refresh_acts()),
        }
    }
}
