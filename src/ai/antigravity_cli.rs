//! Backend that runs Google's Antigravity CLI (`agy`) once per reply, in print mode
//! with JSON output. agy has no switch that turns its tools off. In print mode it
//! denies every tool that would ask first (commands, edits), and each run gets a new
//! empty folder, so its file tools find nothing there. The prompt asks for text only.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use serde_json::Value;

use super::backend::{snippet, AiBackend, AiError, AI_TIMEOUT};
use super::cli_process::{self, prompt_with_system, text_only, CliRun, RunDir};
use crate::domain::ChatMsg;

const NAME: &str = "Antigravity CLI";
/// The longest prompt passed on the command line: Windows allows 32,767 characters
/// for the whole line, Linux 128 KB for one argument.
const MAX_PROMPT: usize = if cfg!(windows) { 30_000 } else { 120_000 };

pub struct AntigravityCli {
    pub path: String,
    pub model: String,
    /// DBZ's own folder for the CLIs; each run works in a new folder inside it.
    pub work_dir: PathBuf,
}

impl AiBackend for AntigravityCli {
    fn models(&self) -> Result<Vec<String>, AiError> {
        Ok(vec![String::new()])
    }

    fn complete(&self, system: &str, msgs: &[ChatMsg], cancel: &AtomicBool) -> Result<String, AiError> {
        text_only(NAME, msgs)?;
        let prompt = prompt_with_system(system, msgs);
        if prompt.chars().count() > MAX_PROMPT {
            return Err(AiError::Spawn(format!("{} failed: the conversation is too long to pass to agy. Start a new chat.", NAME)));
        }
        let run = RunDir::new(&self.work_dir.join("antigravity")).map_err(|e| AiError::Spawn(format!("{} failed: {}", NAME, e)))?;
        // stdin stays closed: agy waits forever for input on an open pipe.
        let r = CliRun { name: NAME, path: &self.path, exe: "agy", args: args(&self.model, &prompt), dir: &run.0, input: None };
        parse_output(&cli_process::run(&r, cancel)?)
    }
}

/// JSON output, a time limit inside DBZ's own, no slash commands, then `-p` and the
/// prompt: `-p` takes the next argument as the prompt, so it comes last.
pub(super) fn args(model: &str, prompt: &str) -> Vec<String> {
    let limit = format!("{}s", AI_TIMEOUT.as_secs().saturating_sub(10));
    let mut a: Vec<String> = ["--output-format", "json", "--print-timeout", &limit, "--disable-slash-commands"].map(str::to_string).to_vec();
    if !model.trim().is_empty() {
        a.extend(["--model".to_string(), model.trim().to_string()]);
    }
    a.extend(["-p".to_string(), prompt.to_string()]);
    a
}

/// The `response` of agy's JSON output when its `status` is `SUCCESS`.
pub(super) fn parse_output(stdout: &str) -> Result<String, AiError> {
    let text = stdout.trim();
    if text.is_empty() {
        return Err(AiError::BadResponse("agy printed no answer. Older versions print nothing into a pipe; update it with `agy update`.".into()));
    }
    // The whole output, or the last line when something came before the JSON.
    let v: Value = serde_json::from_str(text)
        .ok()
        .or_else(|| text.lines().rev().find_map(|l| serde_json::from_str(l.trim()).ok()))
        .ok_or_else(|| AiError::BadResponse(snippet(text, 300)))?;
    let response = v["response"].as_str().unwrap_or_default().trim().to_string();
    let status = v["status"].as_str().unwrap_or("SUCCESS");
    if status != "SUCCESS" {
        let why = if response.is_empty() { format!("{}: {}", status, snippet(text, 300)) } else { response };
        return Err(AiError::BadResponse(why));
    }
    if response.is_empty() {
        return Err(AiError::BadResponse(snippet(text, 300)));
    }
    Ok(response)
}
