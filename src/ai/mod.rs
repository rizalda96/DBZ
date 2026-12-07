//! The AI assistant's brain, without any UI or database access: the tool protocol,
//! the system prompt, and the [`AiBackend`] strategies (the Claude, Antigravity,
//! OpenCode and Kiro command lines, an OpenAI-style URL). [`backend_for`] is the
//! single place that picks one.

mod antigravity_cli;
mod backend;
mod claude_cli;
mod cli_process;
#[cfg(test)]
mod cli_tests;
mod images;
mod kiro_cli;
mod openai;
mod opencode_cli;
mod prompt;
mod protocol;
#[cfg(test)]
mod tests;

pub use backend::{AiBackend, AiError};
pub use prompt::{system_prompt, PromptContext};
pub use protocol::{clip, format_objects, format_sets, format_table, parse_reply, segments, Parsed, MAX_ROWS};

use std::path::PathBuf;

use crate::domain::{AiBackendKind, AiConfig};
use antigravity_cli::AntigravityCli;
use claude_cli::ClaudeCli;
use kiro_cli::KiroCli;
use openai::OpenAiCompat;
use opencode_cli::OpenCodeCli;

/// The backend `cfg` chooses; `work_dir` is the CLIs' own empty working folder.
pub fn backend_for(cfg: &AiConfig, work_dir: PathBuf) -> Box<dyn AiBackend> {
    let (path, model) = cfg.cli().map(|(p, m)| (p.trim().to_string(), m.clone())).unwrap_or_default();
    match cfg.backend {
        AiBackendKind::ClaudeCli => Box::new(ClaudeCli { path, model, work_dir }),
        AiBackendKind::AntigravityCli => Box::new(AntigravityCli { path, model, work_dir }),
        AiBackendKind::OpenCodeCli => Box::new(OpenCodeCli { path, model, work_dir }),
        AiBackendKind::KiroCli => Box::new(KiroCli { path, model, work_dir }),
        AiBackendKind::OpenAiCompat => Box::new(OpenAiCompat { base_url: cfg.base_url.clone(), api_key: cfg.api_key.clone(), model: cfg.model.clone() }),
    }
}
