//! Backend that runs the OpenCode CLI (version 2) once per reply: `opencode run` with
//! JSON events. OpenCode allows every tool by default, so each run gets a new folder
//! whose `.opencode/opencode.json` denies them all three ways: as permission rules, as
//! a policy, and in the `dbz` agent the run uses, which also carries DBZ's system
//! prompt. An OpenCode that can't read that config, or doesn't know the agent, stops
//! with an error instead of answering with its tools on.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde_json::{json, Value};

use super::backend::{snippet, AiBackend, AiError};
use super::cli_process::{self, text_only, transcript, CliRun, RunDir};
use crate::domain::ChatMsg;

const NAME: &str = "OpenCode";
const AGENT: &str = "dbz";
/// The message on the command line; the conversation comes in on stdin.
const INSTRUCTION: &str = "Reply as the assistant to the last message of the conversation above.";

pub struct OpenCodeCli {
    pub path: String,
    pub model: String,
    /// DBZ's own folder for the CLIs; each run works in a new folder inside it.
    pub work_dir: PathBuf,
}

impl AiBackend for OpenCodeCli {
    /// The default, then `opencode models`: one `provider/model` per line.
    fn models(&self) -> Result<Vec<String>, AiError> {
        std::fs::create_dir_all(&self.work_dir).map_err(|e| failed(&e))?;
        let r = CliRun { name: NAME, path: &self.path, exe: "opencode", args: vec!["models".into()], dir: &self.work_dir, input: None };
        let out = cli_process::run(&r, &AtomicBool::new(false))?;
        Ok(parse_models(&out))
    }

    fn complete(&self, system: &str, msgs: &[ChatMsg], cancel: &AtomicBool) -> Result<String, AiError> {
        text_only(NAME, msgs)?;
        let run = RunDir::new(&self.work_dir.join("opencode")).map_err(|e| failed(&e))?;
        write_config(&run.0, system).map_err(|e| failed(&e))?;
        let input = transcript(msgs);
        let r = CliRun { name: NAME, path: &self.path, exe: "opencode", args: args(&self.model), dir: &run.0, input: Some(&input) };
        parse_events(&cli_process::run(&r, cancel)?)
    }
}

fn failed(e: &std::io::Error) -> AiError {
    AiError::Spawn(format!("{} failed: {}", NAME, e))
}

/// A private server (so this folder's config applies), JSON events, the `dbz` agent.
pub(super) fn args(model: &str) -> Vec<String> {
    let mut a: Vec<String> = ["run", "--standalone", "--format", "json", "--agent", AGENT].map(str::to_string).to_vec();
    if !model.trim().is_empty() {
        a.extend(["--model".to_string(), model.trim().to_string()]);
    }
    a.push(INSTRUCTION.to_string());
    a
}

/// The run's config: every tool denied, the `dbz` agent with DBZ's system prompt.
pub(super) fn config(system: &str) -> Value {
    let deny_all = json!([{ "action": "*", "resource": "*", "effect": "deny" }]);
    json!({
        "$schema": "https://opencode.ai/config.json",
        "snapshots": false,
        "permissions": deny_all,
        "policies": [{ "action": "tool.use", "resource": "*", "effect": "deny" }],
        "agents": {
            AGENT: {
                "description": "DBZ's database assistant: answers in text, uses no tools",
                "mode": "primary",
                "system": system,
                "permissions": deny_all,
            }
        }
    })
}

fn write_config(dir: &Path, system: &str) -> std::io::Result<()> {
    let folder = dir.join(".opencode");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("opencode.json"), config(system).to_string())
}

/// The answer: every `text` event's `part.text`, in order. An `error` event, or no
/// text at all, is an error.
pub(super) fn parse_events(stdout: &str) -> Result<String, AiError> {
    let mut text = String::new();
    let mut error = None;
    for v in stdout.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()) {
        match v["type"].as_str() {
            Some("text") => text.push_str(v["part"]["text"].as_str().unwrap_or_default()),
            Some("error") => error = error.or_else(|| Some(error_message(&v))),
            _ => {}
        }
    }
    match (text.trim(), error) {
        ("", Some(e)) => Err(AiError::BadResponse(e)),
        ("", None) => Err(AiError::BadResponse(format!("OpenCode sent no answer: {}", snippet(stdout, 300)))),
        (t, _) => Ok(t.to_string()),
    }
}

fn error_message(v: &Value) -> String {
    let e = &v["error"];
    [&e["data"]["message"], &e["message"], &e["name"], &v["message"]]
        .into_iter()
        .find_map(|m| m.as_str().filter(|s| !s.is_empty()))
        .map_or_else(|| snippet(&v.to_string(), 300), str::to_string)
}

/// The default model (empty), then each `provider/model` that `opencode models` lists.
pub(super) fn parse_models(stdout: &str) -> Vec<String> {
    let mut models: Vec<String> = stdout.lines().filter_map(|l| l.split_whitespace().next()).filter(|m| m.contains('/')).map(str::to_string).collect();
    models.sort();
    models.dedup();
    models.insert(0, String::new());
    models
}
