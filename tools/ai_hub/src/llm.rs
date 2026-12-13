//! Minimal OpenAI-compatible chat client (llama-server, LM Studio, Ollama, cloud APIs).
//! One request = one fresh conversation: the autopilot never carries history between stages,
//! which keeps every prompt inside a small model's context window.

use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One model endpoint. Small and medium models can be mixed per role (coder / reviewer).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfig {
    /// Base URL without `/v1`, e.g. `http://127.0.0.1:8080`.
    pub server: String,
    /// Model name sent in the request (llama-server ignores it).
    pub model: String,
    /// Context window in tokens; prompts are cut to fit `ctx - max_tokens`.
    pub ctx: usize,
    /// Longest reply in tokens.
    pub max_tokens: u32,
    pub temperature: f32,
    /// Qwen3-style thinking (`chat_template_kwargs.enable_thinking`).
    pub thinking: bool,
    /// Name of an environment variable holding an API key (cloud endpoints); empty = none.
    pub api_key_env: String,
    pub timeout_secs: u64,
    /// Extra JSON merged into every request (e.g. `{"reasoning_effort": "low"}`).
    pub extra: Value,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            server: "http://127.0.0.1:8080".into(),
            model: "local".into(),
            ctx: 16384,
            max_tokens: 4096,
            temperature: 0.3,
            thinking: false,
            api_key_env: String::new(),
            timeout_secs: 900,
            extra: Value::Null,
        }
    }
}

impl ModelConfig {
    /// Characters of prompt that fit: (ctx - reply - margin) tokens at ~3 characters per token
    /// (code and Vietnamese tokenize denser than English prose).
    /// shortcut: estimate, not /tokenize; a server "exceeds context" error retries smaller.
    pub fn prompt_chars(&self) -> usize {
        self.ctx.saturating_sub(self.max_tokens as usize + 600) * 3
    }
}

pub struct Reply {
    pub text: String,
    /// Model that actually answered (gateways may route or fall back).
    pub model: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

pub fn health(cfg: &ModelConfig) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).build().into();
    agent.get(format!("{}/health", cfg.server.trim_end_matches('/'))).call().is_ok()
        || agent.get(format!("{}/v1/models", cfg.server.trim_end_matches('/'))).call().is_ok()
}

pub fn chat(cfg: &ModelConfig, system: &str, user: &str) -> Result<Reply> {
    let mut body = json!({
        "model": cfg.model,
        "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }],
        "max_tokens": cfg.max_tokens,
        "temperature": cfg.temperature,
        "stream": false,
    });
    // llama.cpp-only fields: OpenAI-compatible gateways/cloud APIs may reject unknown fields.
    if cfg.server.contains("127.0.0.1") || cfg.server.contains("localhost") {
        body["cache_prompt"] = json!(true);
        body["chat_template_kwargs"] = json!({ "enable_thinking": cfg.thinking });
    }
    if let (Some(b), Some(extra)) = (body.as_object_mut(), cfg.extra.as_object()) {
        for (k, v) in extra {
            b.insert(k.clone(), v.clone());
        }
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(cfg.timeout_secs)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.post(format!("{}/v1/chat/completions", cfg.server.trim_end_matches('/')));
    if !cfg.api_key_env.is_empty() {
        let key = api_key(&cfg.api_key_env).with_context(|| format!("env {} not set (nor in .ai/.env, nor in {})", cfg.api_key_env, agent_env_path().display()))?;
        req = req.header("Authorization", &format!("Bearer {key}"));
    }
    let mut resp = req.send_json(&body).context("model server unreachable")?;
    let status = resp.status();
    let v: Value = resp.body_mut().read_json().context("model reply is not JSON")?;
    if !status.is_success() {
        bail!("model server {}: {}", status, v.get("error").map(|e| e.to_string()).unwrap_or_else(|| v.to_string()));
    }
    let msg = &v["choices"][0]["message"];
    let mut text = msg["content"].as_str().unwrap_or("").to_string();
    if text.trim().is_empty() {
        // Some servers put everything in reasoning_content when thinking runs out of tokens.
        text = msg["reasoning_content"].as_str().unwrap_or("").to_string();
    }
    Ok(Reply {
        text,
        model: v["model"].as_str().unwrap_or("").to_string(),
        prompt_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
    })
}

/// The local agent's secrets file (`%LOCALAPPDATA%\\agent\\.env`): `NAME=value` lines.
fn agent_env_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("agent").join(".env")
}

/// A key from the environment, else from the agent's `.env` (so the gateway key lives in one place).
/// The autopilot loads the repo's `.ai/.env` into the environment first.
fn api_key(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty()).or_else(|| dotenv_value(&std::fs::read_to_string(agent_env_path()).ok()?, name))
}

/// `NAME=value` lines of a `.env` file; comments, blanks and empty values skipped.
pub(crate) fn dotenv_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.trim().split_once('='))
        .map(|(k, v)| (k.trim().trim_start_matches("export ").trim().to_string(), v.trim().trim_matches('"').trim_matches('\'').to_string()))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

fn dotenv_value(text: &str, name: &str) -> Option<String> {
    dotenv_pairs(text).into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

#[cfg(test)]
mod dotenv_tests {
    #[test]
    fn reads_dotenv_lines() {
        let t = "# c\nexport A = \"x y\"\nB=\nDNG_GATEWAY_KEY='k1'\n";
        assert_eq!(super::dotenv_value(t, "A").as_deref(), Some("x y"));
        assert_eq!(super::dotenv_value(t, "B"), None);
        assert_eq!(super::dotenv_value(t, "DNG_GATEWAY_KEY").as_deref(), Some("k1"));
        assert_eq!(super::dotenv_value(t, "NOPE"), None);
        assert_eq!(super::dotenv_pairs("# K=v\nA=1\n").len(), 1);
    }
}
