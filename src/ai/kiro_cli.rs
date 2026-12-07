//! Backend that runs the Kiro CLI (`kiro-cli chat --no-interactive`) once per reply.
//! `--trust-tools=` trusts no tool, and a headless run can't ask, so every tool call
//! is denied. Each run gets a new empty folder, so no project steering is picked up.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use super::backend::{AiBackend, AiError};
use super::cli_process::{self, prompt_with_system, strip_ansi, text_only, CliRun, RunDir};
use crate::domain::ChatMsg;

const NAME: &str = "Kiro CLI";

pub struct KiroCli {
    pub path: String,
    pub model: String,
    /// DBZ's own folder for the CLIs; each run works in a new folder inside it.
    pub work_dir: PathBuf,
}

impl AiBackend for KiroCli {
    fn models(&self) -> Result<Vec<String>, AiError> {
        Ok(vec![String::new()])
    }

    fn complete(&self, system: &str, msgs: &[ChatMsg], cancel: &AtomicBool) -> Result<String, AiError> {
        text_only(NAME, msgs)?;
        let run = RunDir::new(&self.work_dir.join("kiro")).map_err(|e| AiError::Spawn(format!("{} failed: {}", NAME, e)))?;
        // The prompt goes in on stdin, which Kiro reads when no prompt argument is given.
        let input = prompt_with_system(system, msgs);
        let r = CliRun { name: NAME, path: &self.path, exe: "kiro-cli", args: args(&self.model), dir: &run.0, input: Some(&input) };
        parse_output(&cli_process::run(&r, cancel)?)
    }
}

/// Headless, no tool trusted, the model when one is set.
pub(super) fn args(model: &str) -> Vec<String> {
    let mut a: Vec<String> = ["chat", "--no-interactive", "--trust-tools="].map(str::to_string).to_vec();
    if !model.trim().is_empty() {
        a.extend(["--model".to_string(), model.trim().to_string()]);
    }
    a
}

/// The answer as plain text, without colour codes or the `> ` Kiro starts it with.
pub(super) fn parse_output(stdout: &str) -> Result<String, AiError> {
    let text = strip_ansi(stdout);
    let text = text.trim();
    let text = text.strip_prefix("> ").unwrap_or(text).trim();
    if text.is_empty() {
        return Err(AiError::BadResponse("Kiro CLI printed no answer".into()));
    }
    Ok(text.to_string())
}
