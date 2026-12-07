//! AI Settings: which backend answers the chat, and a Test button.

use eframe::egui::{self, RichText, Ui};

use super::ai_cli_guide;
use crate::app::Act;
use crate::domain::{AiBackendKind, AiConfig};
use crate::ui::theme::pal;
use crate::ui::widgets::{buttons, win, Choice};

const FIELD_WIDTH: f32 = 320.0;

pub(super) fn show(ctx: &egui::Context, cfg: &mut AiConfig, test: Option<&Result<String, String>>, testing: bool, acts: &mut Vec<Act>) -> Choice {
    let mut choice = Choice::None;
    win("AI Settings").show(ctx, |ui| {
        ui.set_min_width(460.0);
        backend_picker(ui, cfg);
        ui.add_space(6.0);
        egui::Grid::new("ai_settings").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            let kind = cfg.backend;
            match cfg.cli_mut() {
                Some((path, model)) => cli_fields(ui, kind, path, model),
                None => url_fields(ui, cfg),
            }
        });
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(texts(cfg.backend).hint).size(11.5).color(pal().muted)).wrap());
        ui.add_space(6.0);
        test_row(ui, cfg, test, testing, acts);
        ai_cli_guide::show(ui, cfg);
        choice = buttons(ui, "OK", true);
    });
    choice
}

fn backend_picker(ui: &mut Ui, cfg: &mut AiConfig) {
    ui.horizontal(|ui| {
        ui.label("Answers from:");
        egui::ComboBox::from_id_salt("ai_backend").selected_text(cfg.backend.label()).width(220.0).show_ui(ui, |ui| {
            for kind in AiBackendKind::ALL {
                ui.selectable_value(&mut cfg.backend, kind, kind.label());
            }
        });
    });
}

/// What AI Settings says about each backend.
struct Texts {
    path_hint: &'static str,
    model_hint: &'static str,
    hint: &'static str,
}

fn texts(kind: AiBackendKind) -> Texts {
    let t = |path_hint, model_hint, hint| Texts { path_hint, model_hint, hint };
    match kind {
        AiBackendKind::ClaudeCli => t("claude, claude.exe, or the folder it is in", "empty = the CLI's default", "Runs the Claude command line on this computer, with all of its tools turned off."),
        AiBackendKind::AntigravityCli => t(
            "agy, agy.exe, or the folder it is in",
            "empty = agy's default; `agy models` lists them",
            "Runs agy on this computer in print mode. agy can't turn its tools off; it refuses every tool that needs approval and works in an empty folder. Text only, no pictures.",
        ),
        AiBackendKind::OpenCodeCli => t(
            "opencode, opencode.cmd, or the folder it is in",
            "provider/model, e.g. anthropic/claude-sonnet-5-5",
            "Runs OpenCode 2 on this computer with every tool denied. Text only, no pictures.",
        ),
        AiBackendKind::KiroCli => t("kiro-cli, kiro-cli.exe, or the folder it is in", "empty = Kiro's default", "Runs kiro-cli on this computer with no tool trusted, so it can't use any. Text only, no pictures."),
        AiBackendKind::OpenAiCompat => t("", "", "Any OpenAI-style /chat/completions endpoint, such as 9router."),
    }
}

fn cli_fields(ui: &mut Ui, kind: AiBackendKind, path: &mut String, model: &mut String) {
    let t = texts(kind);
    field(ui, &format!("{} path:", kind.label()), path, t.path_hint, false);
    field(ui, "Model:", model, t.model_hint, false);
}

fn url_fields(ui: &mut Ui, cfg: &mut AiConfig) {
    field(ui, "Base URL:", &mut cfg.base_url, "http://localhost:20128/v1", false);
    field(ui, "API key:", &mut cfg.api_key, "empty when the URL needs none", true);
    field(ui, "Model:", &mut cfg.model, "e.g. a model name your router offers", false);
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).password(secret).desired_width(FIELD_WIDTH));
    ui.end_row();
}

fn test_row(ui: &mut Ui, cfg: &AiConfig, test: Option<&Result<String, String>>, testing: bool, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if ui.add_enabled(!testing, egui::Button::new("Test")).clicked() {
            acts.push(Act::TestAi(cfg.clone()));
        }
        ai_cli_guide::toggle(ui, cfg.backend);
        if testing {
            ui.spinner();
            ui.label("Asking the AI…");
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else if let Some(result) = test {
            let (color, msg) = match result {
                Ok(m) => (pal().ok, m),
                Err(m) => (pal().err, m),
            };
            ui.add(egui::Label::new(RichText::new(msg).color(color)).wrap());
        }
    });
}
