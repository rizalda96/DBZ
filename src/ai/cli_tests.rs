//! The Antigravity, OpenCode and Kiro backends: their arguments, the OpenCode config
//! that turns tools off, and how each one's output is read.

use super::backend::AiError;
use super::cli_process::{prompt_with_system, strip_ansi, text_only};
use super::{antigravity_cli, kiro_cli, opencode_cli};
use crate::domain::{AiBackendKind, AiConfig, AiImage, ChatMsg, Role};

#[test]
fn antigravity_args_end_with_the_prompt_and_never_skip_permissions() {
    let a = antigravity_cli::args("gemini-3.5-flash", "the prompt");
    assert_eq!(a[a.len() - 2..], ["-p".to_string(), "the prompt".to_string()]);
    assert!(a.windows(2).any(|w| w[0] == "--output-format" && w[1] == "json"));
    assert!(a.windows(2).any(|w| w[0] == "--model" && w[1] == "gemini-3.5-flash"));
    assert!(!a.iter().any(|x| x.contains("dangerously")));
    assert!(!antigravity_cli::args(" ", "p").contains(&"--model".to_string()));
}

#[test]
fn antigravity_output_is_the_response_of_a_success() {
    let ok = r#"{"conversation_id":"c1","status":"SUCCESS","response":"Pakai index.","usage":{}}"#;
    assert_eq!(antigravity_cli::parse_output(ok).ok().as_deref(), Some("Pakai index."));
    assert_eq!(antigravity_cli::parse_output(&format!("warming up\n{ok}\n")).ok().as_deref(), Some("Pakai index."));
    let quota = r#"{"status":"ERROR","response":"RESOURCE_EXHAUSTED"}"#;
    assert!(matches!(antigravity_cli::parse_output(quota), Err(AiError::BadResponse(m)) if m.contains("RESOURCE_EXHAUSTED")));
    // Old agy versions print nothing into a pipe.
    assert!(matches!(antigravity_cli::parse_output(""), Err(AiError::BadResponse(m)) if m.contains("agy update")));
}

#[test]
fn opencode_runs_its_dbz_agent_on_a_private_server() {
    let a = opencode_cli::args("anthropic/claude-sonnet-5-5");
    assert_eq!(a[0], "run");
    for flag in ["--standalone", "--agent"] {
        assert!(a.contains(&flag.to_string()), "missing {flag}");
    }
    assert!(a.windows(2).any(|w| w[0] == "--format" && w[1] == "json"));
    assert!(a.windows(2).any(|w| w[0] == "--agent" && w[1] == "dbz"));
    assert!(!a.iter().any(|x| x == "--auto" || x.contains("dangerously")));
}

#[test]
fn opencode_config_denies_every_tool_three_ways() {
    let c = opencode_cli::config("SYS \"quoted\"");
    let deny_all = |rules: &serde_json::Value| rules.as_array().is_some_and(|r| r.iter().any(|x| x["action"] == "*" && x["resource"] == "*" && x["effect"] == "deny"));
    assert!(deny_all(&c["permissions"]));
    assert!(deny_all(&c["agents"]["dbz"]["permissions"]));
    assert_eq!(c["policies"][0]["action"], "tool.use");
    assert_eq!(c["policies"][0]["effect"], "deny");
    assert_eq!(c["agents"]["dbz"]["system"], "SYS \"quoted\"");
}

#[test]
fn opencode_answer_is_the_text_events_joined() {
    let out = "{\"type\":\"step_start\"}\n{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"Pakai \"}}\nnot json\n{\"type\":\"text\",\"part\":{\"text\":\"index.\"}}\n";
    assert_eq!(opencode_cli::parse_events(out).ok().as_deref(), Some("Pakai index."));
    let err = "{\"type\":\"error\",\"error\":{\"name\":\"ProviderAuthError\",\"data\":{\"message\":\"no key\"}}}";
    assert!(matches!(opencode_cli::parse_events(err), Err(AiError::BadResponse(m)) if m == "no key"));
    assert!(opencode_cli::parse_events("{\"type\":\"step_finish\"}").is_err());
}

#[test]
fn opencode_models_are_provider_slash_model_lines() {
    let out = "anthropic/claude-sonnet-5-5\nopenai/gpt-6.1-sol  (default)\nSome header\n\nanthropic/claude-sonnet-5-5\n";
    assert_eq!(opencode_cli::parse_models(out), ["", "anthropic/claude-sonnet-5-5", "openai/gpt-6.1-sol"]);
}

#[test]
fn kiro_trusts_no_tool_and_reads_plain_text() {
    let a = kiro_cli::args("claude-sonnet-5");
    assert_eq!(a[..3], ["chat".to_string(), "--no-interactive".to_string(), "--trust-tools=".to_string()]);
    assert!(!a.iter().any(|x| x == "--trust-all-tools"));
    assert_eq!(kiro_cli::parse_output("\u{1b}[32m> \u{1b}[0mPakai index.\n").ok().as_deref(), Some("Pakai index."));
    assert!(kiro_cli::parse_output("\u{1b}[0m \n").is_err());
}

#[test]
fn colour_codes_go_and_text_stays() {
    assert_eq!(strip_ansi("\u{1b}[1;31mred\u{1b}[0m é"), "red é");
}

#[test]
fn the_text_only_clis_put_dbz_rules_before_the_chat_and_refuse_pictures() {
    let msgs = [ChatMsg::new(Role::User, "kenapa lambat?")];
    let p = prompt_with_system("SYSTEM RULES", &msgs);
    assert!(p.starts_with("SYSTEM RULES") && p.contains("Don't use any of your own tools") && p.contains("kenapa lambat?"));
    assert!(text_only("Kiro CLI", &msgs).is_ok());
    let image = AiImage { name: "a.png".into(), media_type: "image/png".into(), data: vec![1].into() };
    let with = [ChatMsg { role: Role::User, text: "lihat".into(), images: vec![image] }];
    assert!(matches!(text_only("Kiro CLI", &with), Err(AiError::Spawn(m)) if m.starts_with("Kiro CLI can't receive pictures")));
}

#[test]
fn each_cli_keeps_its_own_path_and_model() {
    let mut cfg = AiConfig { backend: AiBackendKind::OpenCodeCli, ..AiConfig::default() };
    assert_eq!(cfg.cli().map(|(p, _)| p.as_str()), Some("opencode"));
    cfg.set_model("anthropic/x".into());
    cfg.backend = AiBackendKind::KiroCli;
    cfg.set_model("auto".into());
    assert_eq!((cfg.opencode.model.as_str(), cfg.kiro.model.as_str(), cfg.cli_model.as_str()), ("anthropic/x", "auto", ""));
    assert_eq!(cfg.current_model(), "auto");
    cfg.backend = AiBackendKind::OpenAiCompat;
    assert!(cfg.cli().is_none());
    // Settings saved before these CLIs existed get their defaults.
    let old: AiConfig = serde_json::from_str(r#"{"backend":"ClaudeCli","cli_path":"C:/x/claude.exe"}"#).expect("valid");
    assert_eq!((old.antigravity.path.as_str(), old.kiro.path.as_str(), old.cli_path.as_str()), ("agy", "kiro-cli", "C:/x/claude.exe"));
}
