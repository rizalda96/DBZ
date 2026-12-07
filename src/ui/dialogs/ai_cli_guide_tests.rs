use eframe::egui::{self, epaint, Event, PointerButton, Pos2, RawInput, Rect, Shape};

use super::{guide, show, this_guide, toggle};
use crate::domain::{AiBackendKind, AiConfig};

/// Runs the toggle and the guide for a few frames with `events` in the first; the
/// texts drawn in the last.
fn frames(ctx: &egui::Context, cfg: &mut AiConfig, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let mut events = Some(events);
    let mut drawn = vec![];
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))), events: events.take().unwrap_or_default(), ..Default::default() };
        let kind = cfg.backend;
        // Laid out like AI Settings: the toggle sits in the Test row.
        let mut out = ctx.run_ui(input, |ui| {
            ui.horizontal(|ui| toggle(ui, kind));
            show(ui, cfg);
        });
        out.textures_delta.clear();
        drawn = out.shapes.iter().filter_map(|cs| match &cs.shape { Shape::Text(epaint::TextShape { galley, pos, .. }) => Some((galley.text().to_string(), *pos)), _ => None }).collect();
    }
    drawn
}

fn click(drawn: &[(String, Pos2)], label: &str) -> Vec<Event> {
    let at = drawn.iter().find(|(s, _)| s == label).unwrap_or_else(|| panic!("no {label} in {drawn:?}")).1 + egui::vec2(3.0, 5.0);
    let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    vec![Event::PointerMoved(at), b(true), b(false)]
}

#[test]
fn the_button_opens_the_chosen_clis_steps_and_fills_its_path() {
    for kind in [AiBackendKind::ClaudeCli, AiBackendKind::KiroCli] {
        let ctx = egui::Context::default();
        let mut cfg = AiConfig { backend: kind, ..AiConfig::default() };
        cfg.cli_mut().expect("a CLI").0.clear();
        let closed = frames(&ctx, &mut cfg, vec![]);
        assert!(!closed.iter().any(|(s, _)| s.starts_with("Connect ")));
        let open = frames(&ctx, &mut cfg, click(&closed, "Setup Guide"));
        let g = this_guide(kind).expect("a guide");
        assert!(open.iter().any(|(s, _)| *s == format!("Connect {} on {}", g.name, g.os)), "{open:?}");
        assert!(open.iter().any(|(s, _)| *s == g.install[0].text));
        frames(&ctx, &mut cfg, click(&open, "Use this path"));
        assert_eq!(cfg.cli().map(|(p, _)| p.as_str()), Some(g.path.as_str()));
    }
}

#[test]
fn the_url_backend_has_no_guide() {
    let ctx = egui::Context::default();
    let mut cfg = AiConfig { backend: AiBackendKind::OpenAiCompat, ..AiConfig::default() };
    assert!(!frames(&ctx, &mut cfg, vec![]).iter().any(|(s, _)| s == "Setup Guide"));
}

#[test]
fn each_system_gets_its_own_install_and_path() {
    let w = guide(AiBackendKind::ClaudeCli, "windows", "C:\\Users\\me").expect("guide");
    assert_eq!((w.os, w.shell, w.path.as_str()), ("Windows", "PowerShell", "C:\\Users\\me\\.local\\bin"));
    assert_eq!(w.install[0].text, "irm https://claude.ai/install.ps1 | iex");
    let m = guide(AiBackendKind::ClaudeCli, "macos", "/Users/me").expect("guide");
    assert_eq!((m.os, m.path.as_str()), ("macOS", "/Users/me/.local/bin/claude"));
    assert!(m.install.iter().any(|c| c.text == "brew install --cask claude-code"));
    assert_eq!(guide(AiBackendKind::ClaudeCli, "freebsd", "/home/me").expect("guide").os, "Linux");
}

#[test]
fn the_new_clis_install_their_own_way_on_each_system() {
    let agy = guide(AiBackendKind::AntigravityCli, "linux", "/home/me").expect("guide");
    assert_eq!((agy.install[0].text.as_str(), agy.path.as_str(), agy.version.as_str()), ("curl -fsSL https://antigravity.google/cli/install.sh | bash", "/home/me/.local/bin/agy", "agy --version"));
    let oc = guide(AiBackendKind::OpenCodeCli, "windows", "C:\\Users\\me").expect("guide");
    assert_eq!((oc.install[0].text.as_str(), oc.path.as_str()), ("npm install -g @opencode/cli", "opencode"));
    assert_eq!(guide(AiBackendKind::OpenCodeCli, "macos", "/Users/me").expect("guide").path, "/Users/me/.opencode/bin/opencode");
    let kiro = guide(AiBackendKind::KiroCli, "windows", "C:\\Users\\me").expect("guide");
    assert_eq!((kiro.install[0].text.as_str(), kiro.sign_in.1.text.as_str()), ("irm 'https://cli.kiro.dev/install.ps1' | iex", "kiro-cli login"));
    assert!(guide(AiBackendKind::OpenAiCompat, "linux", "/home/me").is_none());
}
