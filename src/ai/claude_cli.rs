//! Backend that runs the Claude command line once per reply. The CLI gets no tools,
//! no MCP servers and an empty working folder, so it can only answer in text.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde_json::{json, Value};

use super::backend::{snippet, AiBackend, AiError};
use super::cli_process::{self, transcript, unique_name, CliRun};
use super::images::{base64, current_images};
use crate::domain::{AiImage, ChatMsg};

pub struct ClaudeCli {
    pub path: String,
    pub model: String,
    /// An empty folder of DBZ's own, so no project files or CLAUDE.md are picked up.
    pub work_dir: PathBuf,
}

/// The default, then the aliases `--model` accepts. A full model id can still be set in AI Settings.
pub(super) const CLI_MODELS: [&str; 4] = ["", "sonnet", "opus", "haiku"];

impl AiBackend for ClaudeCli {
    fn models(&self) -> Result<Vec<String>, AiError> {
        Ok(CLI_MODELS.iter().map(|m| m.to_string()).collect())
    }

    fn complete(&self, system: &str, msgs: &[ChatMsg], cancel: &AtomicBool) -> Result<String, AiError> {
        let io = |e: std::io::Error| AiError::Spawn(format!("Claude CLI failed: {}", e));
        std::fs::create_dir_all(&self.work_dir).map_err(io)?;
        let system_file = self.work_dir.join(unique_name("system-prompt", "txt"));
        std::fs::write(&system_file, system).map_err(io)?;
        let result = self.run(&system_file, msgs, cancel);
        // Only a leftover temp file if this fails; the next run uses its own name.
        let _ = std::fs::remove_file(&system_file);
        result
    }
}

impl ClaudeCli {
    fn run(&self, system_file: &Path, msgs: &[ChatMsg], cancel: &AtomicBool) -> Result<String, AiError> {
        // Images need the JSON input format; plain text keeps the simpler one.
        let images = current_images(msgs);
        let streaming = !images.is_empty();
        let input = if streaming { stream_input(&transcript(msgs), images) } else { transcript(msgs) };
        let r = CliRun { name: "Claude CLI", path: &self.path, exe: "claude", args: args(&self.model, system_file, streaming), dir: &self.work_dir, input: Some(&input) };
        let out = cli_process::run(&r, cancel)?;
        if streaming {
            parse_stream_output(&out)
        } else {
            parse_output(&out)
        }
    }
}

/// Print mode, JSON output, every built-in tool off, no MCP servers, nothing saved.
/// A CLI too old for one of these flags exits with an error instead of running with tools.
/// `streaming` switches to JSON lines in and out, which is how images are sent.
pub(super) fn args(model: &str, system_file: &Path, streaming: bool) -> Vec<String> {
    let format: &[&str] = if streaming { &["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"] } else { &["--output-format", "json"] };
    let rest = ["--tools", "", "--strict-mcp-config", "--no-session-persistence", "--system-prompt-file"];
    let mut a: Vec<String> = std::iter::once("-p").chain(format.iter().copied()).chain(rest).map(str::to_string).collect();
    a.push(system_file.to_string_lossy().to_string());
    if !model.trim().is_empty() {
        a.push("--model".into());
        a.push(model.trim().to_string());
    }
    a
}

/// The `result` of the CLI's JSON output.
pub(super) fn parse_output(stdout: &str) -> Result<String, AiError> {
    let v: Value = serde_json::from_str(stdout.trim()).map_err(|_| AiError::BadResponse(snippet(stdout, 300)))?;
    result_of(&v, stdout)
}

/// The `result` line of the CLI's JSON-lines output (the last one, after the events).
pub(super) fn parse_stream_output(stdout: &str) -> Result<String, AiError> {
    let line = stdout.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()).find(|v| v["type"] == "result");
    let v = line.ok_or_else(|| AiError::BadResponse(snippet(stdout, 300)))?;
    result_of(&v, stdout)
}

/// The answer in a `result` object, or why there is none.
fn result_of(v: &Value, raw: &str) -> Result<String, AiError> {
    let result = v["result"].as_str().unwrap_or_default().to_string();
    let failed = v["is_error"].as_bool().unwrap_or(false) || v["subtype"].as_str().is_some_and(|s| s != "success");
    if failed {
        return Err(AiError::BadResponse(if result.is_empty() { snippet(raw, 300) } else { result }));
    }
    if result.is_empty() {
        return Err(AiError::BadResponse(snippet(raw, 300)));
    }
    Ok(result)
}

/// One JSON user message: the transcript, then the latest message's images.
pub(super) fn stream_input(transcript: &str, images: &[AiImage]) -> String {
    let mut content = vec![json!({"type": "text", "text": transcript})];
    content.extend(images.iter().map(|i| json!({"type": "image", "source": {"type": "base64", "media_type": i.media_type, "data": base64(&i.data)}})));
    format!("{}\n", json!({"type": "user", "message": {"role": "user", "content": content}, "parent_tool_use_id": null}))
}
