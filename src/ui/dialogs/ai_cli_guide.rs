//! The Setup Guide in AI Settings: how to install and connect the chosen CLI, written
//! for the system DBZ runs on. Commands come from each CLI's own install pages.

use eframe::egui::{self, RichText, Ui};

use crate::domain::{AiBackendKind, AiConfig};
use crate::ui::theme::pal;

/// One command to type, and what it is for.
pub(super) struct Cmd {
    pub label: &'static str,
    pub text: String,
}

pub(super) struct Guide {
    /// The CLI, e.g. "Kiro CLI".
    pub name: &'static str,
    pub os: &'static str,
    /// Where to type the commands.
    pub shell: &'static str,
    pub install: Vec<Cmd>,
    /// What signing in takes, and the command for it.
    pub sign_in: (&'static str, Cmd),
    pub version: String,
    /// What to put in the path field.
    pub path: String,
    /// Said under the path; empty for none.
    pub path_note: &'static str,
    pub site: &'static str,
}

fn cmd(label: &'static str, text: &str) -> Cmd {
    Cmd { label, text: text.to_string() }
}

/// (name shown, shell) for `os` (`std::env::consts::OS`); anything else is a Linux.
fn system(os: &str) -> (&'static str, &'static str) {
    match os {
        "windows" => ("Windows", "PowerShell"),
        "macos" => ("macOS", "Terminal"),
        _ => ("Linux", "a terminal"),
    }
}

const FINDER: &str = "Apps opened from Finder don't get the shell's PATH, so give the full path.";

/// The steps for `kind` on `os`, with `home` the user's home folder; None for the URL backend.
pub(super) fn guide(kind: AiBackendKind, os: &str, home: &str) -> Option<Guide> {
    let (os_name, shell) = system(os);
    let win = os_name == "Windows";
    let mac = os_name == "macOS";
    // (name, executable, site), then the install commands, the sign-in and the path.
    let g = |(name, exe, site): (&'static str, &str, &'static str), install, sign_in, (path, path_note)| Guide { name, os: os_name, shell, install, sign_in, version: format!("{exe} --version"), path, path_note, site };
    let at = |rel: &str| if win { format!("{home}\\{}", rel.replace('/', "\\")) } else { format!("{home}/{rel}") };
    Some(match kind {
        AiBackendKind::ClaudeCli => {
            let install = match os_name {
                "Windows" => vec![cmd("Installer", "irm https://claude.ai/install.ps1 | iex"), cmd("or WinGet", "winget install Anthropic.ClaudeCode")],
                "macOS" => vec![cmd("Installer", "curl -fsSL https://claude.ai/install.sh | bash"), cmd("or Homebrew", "brew install --cask claude-code")],
                _ => vec![cmd("Installer", "curl -fsSL https://claude.ai/install.sh | bash")],
            };
            let path = match os_name {
                "Windows" => (at(".local/bin"), "The installer's folder. With WinGet or npm, `claude` on PATH is enough."),
                "macOS" => (at(".local/bin/claude"), "Apps opened from Finder don't get the shell's PATH, so give the full path. Homebrew puts it in /opt/homebrew/bin/claude."),
                _ => (at(".local/bin/claude"), ""),
            };
            let sign_in = ("Sign in once: run `claude` and follow the browser prompts. It needs a Claude Pro, Max, Team, Enterprise or Console account.", cmd("Sign in", "claude"));
            g(("the Claude CLI", "claude", "https://code.claude.com/docs/en/setup"), install, sign_in, path)
        }
        AiBackendKind::AntigravityCli => {
            let install = if win { cmd("Installer", "irm https://antigravity.google/cli/install.ps1 | iex") } else { cmd("Installer", "curl -fsSL https://antigravity.google/cli/install.sh | bash") };
            let path = if win { ("agy".into(), "Open a new terminal after installing. If Test can't find agy, run `where.exe agy` and paste what it prints.") } else { (at(".local/bin/agy"), if mac { FINDER } else { "" }) };
            let sign_in = ("Sign in once: run `agy` and choose Google sign-in; it opens the browser.", cmd("Sign in", "agy"));
            g(("the Antigravity CLI", "agy", "https://antigravity.google"), vec![install], sign_in, path)
        }
        AiBackendKind::OpenCodeCli => {
            let install = match os_name {
                "Windows" => vec![cmd("npm", "npm install -g @opencode/cli")],
                "macOS" => vec![cmd("Installer", "curl -fsSL https://opencode.ai/v2/install | bash"), cmd("or Homebrew", "brew install anomalyco/tap/opencode-v2")],
                _ => vec![cmd("Installer", "curl -fsSL https://opencode.ai/v2/install | bash")],
            };
            let path = match os_name {
                "Windows" => ("opencode".into(), "Needs Node.js. DBZ needs OpenCode 2; the older `opencode-ai` npm package is version 1."),
                "macOS" => (at(".opencode/bin/opencode"), "Apps opened from Finder don't get the shell's PATH, so give the full path. With Homebrew, `which opencode` prints it."),
                _ => (at(".opencode/bin/opencode"), ""),
            };
            let sign_in = ("Connect a model provider once, for example Anthropic:", cmd("Sign in", "opencode auth login anthropic"));
            g(("OpenCode", "opencode", "https://opencode.ai/docs"), install, sign_in, path)
        }
        AiBackendKind::KiroCli => {
            let install = if win { cmd("Installer", "irm 'https://cli.kiro.dev/install.ps1' | iex") } else { cmd("Installer", "curl -fsSL https://cli.kiro.dev/install | bash") };
            let note = if win { "Open a new PowerShell window after installing. If Test can't find kiro-cli, run `where.exe kiro-cli` and paste what it prints." } else if mac { "Apps opened from Finder don't get the shell's PATH: run `which kiro-cli` and paste the full path." } else { "" };
            let sign_in = ("Sign in once and finish in the browser:", cmd("Sign in", "kiro-cli login"));
            g(("the Kiro CLI", "kiro-cli", "https://kiro.dev/docs/cli/"), vec![install], sign_in, ("kiro-cli".into(), note))
        }
        AiBackendKind::OpenAiCompat => return None,
    })
}

/// Whether the guide is open, in egui's memory. One fixed id: the toggle and the
/// steps are drawn in different parts of the dialog, whose own ids differ.
fn open_id() -> egui::Id {
    egui::Id::unique("ai_cli_guide_open")
}

/// The guide for `kind` on this computer.
fn this_guide(kind: AiBackendKind) -> Option<Guide> {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|_| "~".into());
    guide(kind, std::env::consts::OS, &home)
}

/// The button that shows or hides the guide, for the row under the fields.
pub(super) fn toggle(ui: &mut Ui, kind: AiBackendKind) {
    let Some(g) = this_guide(kind) else { return };
    let id = open_id();
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let label = if open { "Hide Setup Guide" } else { "Setup Guide" };
    if ui.button(label).on_hover_text(format!("How to install and connect {} on {}", g.name, g.os)).clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
}

/// The steps for the chosen CLI, when the toggle has them open.
pub(super) fn show(ui: &mut Ui, cfg: &mut AiConfig) {
    let Some(g) = this_guide(cfg.backend).filter(|_| ui.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false)) else { return };
    egui::Frame::group(ui.style()).fill(pal().faint_bg).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(format!("Connect {} on {}", g.name, g.os)).strong());
        ui.add_space(4.0);
        step(ui, 1, &format!("Install it. In {}, run:", g.shell));
        for c in &g.install {
            command(ui, c);
        }
        step(ui, 2, g.sign_in.0);
        command(ui, &g.sign_in.1);
        step(ui, 3, "Check that it works:");
        command(ui, &cmd("Version", &g.version));
        step(ui, 4, "Put where it is in the path field above:");
        path_row(ui, cfg, &g.path);
        if !g.path_note.is_empty() {
            note(ui, g.path_note);
        }
        step(ui, 5, "Press Test.");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.hyperlink_to(format!("More about {}", g.name.trim_start_matches("the ")), g.site);
        });
    });
}

fn path_row(ui: &mut Ui, cfg: &mut AiConfig, path: &str) {
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(RichText::new(path).monospace());
        if ui.small_button("Use this path").clicked() {
            if let Some((p, _)) = cfg.cli_mut() {
                *p = path.to_string();
            }
        }
    });
}

fn step(ui: &mut Ui, n: usize, text: &str) {
    ui.add_space(2.0);
    ui.label(format!("{n}. {text}"));
}

fn note(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.add(egui::Label::new(RichText::new(text).size(11.5).color(pal().muted)).wrap());
    });
}

/// A command in monospace with a button that copies it.
fn command(ui: &mut Ui, c: &Cmd) {
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(RichText::new(c.label).size(11.5).color(pal().muted));
        ui.label(RichText::new(&c.text).monospace());
        if ui.small_button("Copy").on_hover_text("Copy the command").clicked() {
            ui.ctx().copy_text(c.text.clone());
        }
    });
}

#[cfg(test)]
#[path = "ai_cli_guide_tests.rs"]
mod tests;
