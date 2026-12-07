//! The AI assistant's data: its settings, the conversation and the tools it may call.

use serde::{Deserialize, Serialize};

/// Where the assistant's answers come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiBackendKind {
    /// The Claude command line on this computer.
    #[default]
    ClaudeCli,
    /// An OpenAI-style `/chat/completions` URL (e.g. 9router).
    OpenAiCompat,
    /// Google's Antigravity command line (`agy`).
    AntigravityCli,
    /// The OpenCode command line, version 2.
    OpenCodeCli,
    /// The Kiro command line (`kiro-cli`).
    KiroCli,
}

impl AiBackendKind {
    /// In the order AI Settings lists them.
    pub const ALL: [AiBackendKind; 5] = [AiBackendKind::ClaudeCli, AiBackendKind::AntigravityCli, AiBackendKind::OpenCodeCli, AiBackendKind::KiroCli, AiBackendKind::OpenAiCompat];

    pub fn label(self) -> &'static str {
        match self {
            AiBackendKind::ClaudeCli => "Claude CLI",
            AiBackendKind::AntigravityCli => "Antigravity CLI",
            AiBackendKind::OpenCodeCli => "OpenCode CLI",
            AiBackendKind::KiroCli => "Kiro CLI",
            AiBackendKind::OpenAiCompat => "OpenAI-compatible URL",
        }
    }
}

/// Where one CLI is and which model it uses.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CliSettings {
    /// The executable, the folder it is in, or a bare name looked up on PATH.
    pub path: String,
    /// Empty = the CLI's default model.
    pub model: String,
}

impl CliSettings {
    fn named(path: &str) -> Self {
        CliSettings { path: path.into(), model: String::new() }
    }
}

/// AI settings, saved in `settings.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub backend: AiBackendKind,
    /// The `claude` executable; a bare name is looked up on PATH.
    pub cli_path: String,
    /// Empty = the CLI's default model.
    pub cli_model: String,
    pub antigravity: CliSettings,
    pub opencode: CliSettings,
    pub kiro: CliSettings,
    /// Up to `/v1`, e.g. `http://localhost:20128/v1`.
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl AiConfig {
    /// (path, model) of the chosen CLI; None for the URL backend.
    pub fn cli(&self) -> Option<(&String, &String)> {
        match self.backend {
            AiBackendKind::ClaudeCli => Some((&self.cli_path, &self.cli_model)),
            AiBackendKind::AntigravityCli => Some((&self.antigravity.path, &self.antigravity.model)),
            AiBackendKind::OpenCodeCli => Some((&self.opencode.path, &self.opencode.model)),
            AiBackendKind::KiroCli => Some((&self.kiro.path, &self.kiro.model)),
            AiBackendKind::OpenAiCompat => None,
        }
    }

    /// [`AiConfig::cli`], to change.
    pub fn cli_mut(&mut self) -> Option<(&mut String, &mut String)> {
        match self.backend {
            AiBackendKind::ClaudeCli => Some((&mut self.cli_path, &mut self.cli_model)),
            AiBackendKind::AntigravityCli => Some((&mut self.antigravity.path, &mut self.antigravity.model)),
            AiBackendKind::OpenCodeCli => Some((&mut self.opencode.path, &mut self.opencode.model)),
            AiBackendKind::KiroCli => Some((&mut self.kiro.path, &mut self.kiro.model)),
            AiBackendKind::OpenAiCompat => None,
        }
    }

    /// The model the chosen backend uses; empty means the backend's default.
    pub fn current_model(&self) -> &str {
        self.cli().map_or(self.model.as_str(), |(_, m)| m.as_str())
    }

    /// Sets the model of the chosen backend; the others keep their own.
    pub fn set_model(&mut self, model: String) {
        match self.cli_mut() {
            Some((_, m)) => *m = model,
            None => self.model = model,
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig {
            backend: AiBackendKind::ClaudeCli,
            cli_path: "claude".into(),
            cli_model: String::new(),
            antigravity: CliSettings::named("agy"),
            opencode: CliSettings::named("opencode"),
            kiro: CliSettings::named("kiro-cli"),
            base_url: "http://localhost:20128/v1".into(),
            api_key: String::new(),
            model: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    /// What DBZ answers to a tool call.
    ToolResult,
}

/// An image attached to a user message.
#[derive(Clone, Debug, PartialEq)]
pub struct AiImage {
    /// As the chat shows it, e.g. "pasted-1.png".
    pub name: String,
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`.
    pub media_type: String,
    /// Shared, so the chat can show the picture without copying it.
    pub data: std::sync::Arc<[u8]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatMsg {
    pub role: Role,
    pub text: String,
    /// Only on user messages.
    pub images: Vec<AiImage>,
}

impl ChatMsg {
    /// A message without images.
    pub fn new(role: Role, text: impl Into<String>) -> Self {
        ChatMsg { role, text: text.into(), images: vec![] }
    }
}

/// Tools that read the database on the AI's own connection.
#[derive(Clone, Debug, PartialEq)]
pub enum DbRead {
    ListObjects,
    DescribeTable { table: String },
    GetDdl { name: String, is_view: bool },
    Select { sql: String },
    Explain { sql: String },
}

impl DbRead {
    /// What the loading indicator says while it runs.
    pub fn label(&self) -> String {
        match self {
            DbRead::ListObjects => "Listing objects…".into(),
            DbRead::DescribeTable { table } => format!("Reading columns of `{}`…", table),
            DbRead::GetDdl { name, .. } => format!("Reading DDL of `{}`…", name),
            DbRead::Select { .. } => "Running SELECT…".into(),
            DbRead::Explain { .. } => "Running EXPLAIN…".into(),
        }
    }
}

/// Everything the AI can ask DBZ to do.
#[derive(Clone, Debug, PartialEq)]
pub enum AiTool {
    Db(DbRead),
    /// The SQL in the active editor tab on the same connection.
    ActiveEditor,
    /// A change for the user to confirm; it opens in an editor and never runs by itself.
    ProposeChange { title: String, sql: String, view: Option<String> },
}

impl AiTool {
    pub fn label(&self) -> String {
        match self {
            AiTool::Db(read) => read.label(),
            AiTool::ActiveEditor => "Reading the active editor…".into(),
            AiTool::ProposeChange { .. } => "Waiting for your confirmation".into(),
        }
    }
}

/// A piece of an answer as the chat shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Text(String),
    Sql(String),
}
