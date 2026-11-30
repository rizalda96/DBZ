//! Backend for OpenAI-style `/chat/completions` URLs, such as 9router.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};

use super::backend::{snippet, AiBackend, AiError, AI_TIMEOUT};
use super::images::{base64, image_note, sends_images};
use crate::domain::{ChatMsg, Role};

pub struct OpenAiCompat {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl AiBackend for OpenAiCompat {
    /// A blocking request; `cancel` is not checked, the caller drops a stopped reply.
    fn complete(&self, system: &str, msgs: &[ChatMsg], _cancel: &AtomicBool) -> Result<String, AiError> {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.is_empty() || self.model.trim().is_empty() {
            return Err(AiError::NotConfigured("set the URL and the model in AI Settings".into()));
        }
        // ureq is built without its `json` feature, so the body goes as a string.
        let req = self.authorized(agent()?.post(&format!("{}/chat/completions", base))).set("Content-Type", "application/json");
        let body = read_body(req.send_string(&request_body(system, msgs, self.model.trim()).to_string()))?;
        parse_response(&body)
    }

    /// `GET /models`, which OpenAI-style servers such as 9router answer with every model they route.
    fn models(&self) -> Result<Vec<String>, AiError> {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(AiError::NotConfigured("set the URL in AI Settings".into()));
        }
        let body = read_body(self.authorized(agent()?.get(&format!("{}/models", base))).call())?;
        parse_models(&body)
    }
}

impl OpenAiCompat {
    fn authorized(&self, req: ureq::Request) -> ureq::Request {
        match self.api_key.trim() {
            "" => req,
            key => req.set("Authorization", &format!("Bearer {}", key)),
        }
    }
}

fn agent() -> Result<ureq::Agent, AiError> {
    let tls = native_tls::TlsConnector::new().map_err(|e| AiError::Http(e.to_string()))?;
    Ok(ureq::AgentBuilder::new().tls_connector(Arc::new(tls)).timeout(AI_TIMEOUT).build())
}

fn read_body(sent: Result<ureq::Response, ureq::Error>) -> Result<String, AiError> {
    match sent {
        Ok(r) => r.into_string().map_err(|e| AiError::Http(e.to_string())),
        Err(ureq::Error::Status(code, r)) => Err(status_error(code, r)),
        // The transport error names the URL and the cause, never the headers.
        Err(e) => Err(AiError::Http(e.to_string())),
    }
}

/// The model ids of a `/models` answer, sorted.
pub(super) fn parse_models(body: &str) -> Result<Vec<String>, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|_| AiError::BadResponse(snippet(body, 300)))?;
    let data = v["data"].as_array().ok_or_else(|| AiError::BadResponse(snippet(body, 300)))?;
    let mut ids: Vec<String> = data.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn status_error(code: u16, r: ureq::Response) -> AiError {
    let body = r.into_string().unwrap_or_default();
    let msg = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["error"]["message"].as_str().map(str::to_string)).unwrap_or(body);
    AiError::Http(format!("HTTP {}: {}", code, snippet(&msg, 500)))
}

/// The request: the system prompt first; tool results go as user messages, since
/// this protocol doesn't use the API's own tool calls.
pub(super) fn request_body(system: &str, msgs: &[ChatMsg], model: &str) -> Value {
    let mut messages = vec![json!({"role": "system", "content": system})];
    messages.extend(msgs.iter().enumerate().map(|(i, m)| match m.role {
        Role::User => json!({"role": "user", "content": user_content(msgs, i)}),
        Role::Assistant => json!({"role": "assistant", "content": m.text}),
        Role::ToolResult => json!({"role": "user", "content": format!("[tool result]\n{}", m.text)}),
    }));
    json!({"model": model, "messages": messages})
}

/// Plain text, or text plus `image_url` parts when this message's images are sent.
fn user_content(msgs: &[ChatMsg], i: usize) -> Value {
    let m = &msgs[i];
    let text = match image_note(msgs, i) {
        Some(note) => format!("{}\n{}", m.text, note),
        None => m.text.clone(),
    };
    if !sends_images(msgs, i) {
        return Value::String(text);
    }
    let mut parts = vec![json!({"type": "text", "text": text})];
    parts.extend(m.images.iter().map(|img| json!({"type": "image_url", "image_url": {"url": format!("data:{};base64,{}", img.media_type, base64(&img.data))}})));
    Value::Array(parts)
}

/// The first choice's text, or the error the server sent.
pub(super) fn parse_response(body: &str) -> Result<String, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|_| AiError::BadResponse(snippet(body, 300)))?;
    if let Some(msg) = v["error"]["message"].as_str() {
        return Err(AiError::BadResponse(msg.to_string()));
    }
    v["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or_else(|| AiError::BadResponse(snippet(body, 300)))
}
