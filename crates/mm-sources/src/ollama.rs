//! Ollama, the local model runner on this PC (default http://127.0.0.1:11434). Reports are read
//! here and never leave the PC.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use serde::Deserialize;
use serde_json::{json, Value};

pub const DEFAULT_URL: &str = "http://127.0.0.1:11434";

/// Only this PC or the home network.
pub fn base_ok(base: &str) -> bool {
    crate::newsdesk::base_ok(base)
}

#[derive(Deserialize)]
struct Tags {
    #[serde(default)]
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    name: String,
    #[serde(default)]
    size: u64,
}

/// Installed models (name, size in bytes), as `/api/tags` lists them.
pub fn parse_tags(text: &str) -> Result<Vec<(String, u64)>> {
    let t: Tags = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    Ok(t.models.into_iter().map(|m| (m.name, m.size)).collect())
}

/// Picks a model for reading reports: the setting if it is installed, otherwise the largest
/// installed chat model of the families that read documents well. Embedding models are skipped.
pub fn pick_model(installed: &[(String, u64)], wanted: &str) -> Option<String> {
    if !wanted.trim().is_empty() {
        return installed.iter().find(|(n, _)| n == wanted.trim() || n.split(':').next() == Some(wanted.trim())).map(|(n, _)| n.clone());
    }
    const FAMILIES: &[&str] = &["qwen3", "gemma", "gpt-oss", "qwen2.5", "llama3", "mistral", "phi4"];
    let chat: Vec<&(String, u64)> = installed.iter().filter(|(n, _)| !n.contains("embed") && !n.contains("bge") && !n.contains("vision")).collect();
    for f in FAMILIES {
        let mut c: Vec<&&(String, u64)> = chat.iter().filter(|(n, _)| n.starts_with(f)).collect();
        // Big enough to read well, small enough to fit beside the rest (under ~24 GB).
        c.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
        if let Some(m) = c.iter().find(|(_, s)| *s < 24_000_000_000).or(c.last()) {
            return Some(m.0.clone());
        }
    }
    chat.first().map(|(n, _)| n.clone())
}

/// The body of a chat call that must answer JSON in `schema`.
pub fn chat_body(model: &str, system: &str, user: &str, schema: &Value, num_ctx: u32) -> Value {
    json!({
        "model": model,
        "stream": false,
        "format": schema,
        "keep_alive": "5m",
        "options": { "temperature": 0.1, "num_ctx": num_ctx },
        "messages": [ { "role": "system", "content": system }, { "role": "user", "content": user } ],
    })
}

/// The model's answer from a chat reply: the JSON it wrote (thinking, if any, left out).
pub fn parse_chat(text: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    if let Some(e) = v["error"].as_str() {
        return Err(SourceError::Parse(format!("Ollama: {e}")));
    }
    let content = v["message"]["content"].as_str().unwrap_or("");
    let content = match content.find("</think>") {
        Some(i) => &content[i + 8..],
        None => content,
    };
    let start = content.find('{').ok_or_else(|| SourceError::Parse("model gave no JSON".into()))?;
    let end = content.rfind('}').ok_or_else(|| SourceError::Parse("model gave no JSON".into()))?;
    serde_json::from_str(&content[start..=end]).map_err(|e| SourceError::Parse(format!("model's JSON: {e}")))
}

pub async fn models(client: &reqwest::Client, base: &str) -> Result<Vec<(String, u64)>> {
    noted(&seen::OLLAMA, async {
        if !base_ok(base) {
            return Err(SourceError::BadSymbol(base.into()));
        }
        let r = client.get(format!("{}/api/tags", base.trim_end_matches('/'))).timeout(std::time::Duration::from_secs(5)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Ollama", status: r.status().as_u16() });
        }
        parse_tags(&r.text().await?)
    })
    .await
}

/// One chat call (can take minutes on a big model).
pub async fn chat_json(client: &reqwest::Client, base: &str, body: &Value) -> Result<Value> {
    noted(&seen::OLLAMA, async {
        if !base_ok(base) {
            return Err(SourceError::BadSymbol(base.into()));
        }
        let r = client.post(format!("{}/api/chat", base.trim_end_matches('/'))).timeout(std::time::Duration::from_secs(900)).json(body).send().await?;
        let status = r.status();
        let text = r.text().await?;
        if !status.is_success() {
            let msg = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            return Err(SourceError::Parse(format!("Ollama answered {}: {msg}", status.as_u16())));
        }
        parse_chat(&text)
    })
    .await
}

/// Asks Ollama to unload a model now (frees the graphics card).
pub async fn unload(client: &reqwest::Client, base: &str, model: &str) {
    if base_ok(base) {
        let _ = client.post(format!("{}/api/generate", base.trim_end_matches('/'))).json(&json!({ "model": model, "keep_alive": 0 })).send().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking() {
        let m = vec![("nomic-embed-text:latest".to_string(), 300_000_000), ("gemma4:31b".to_string(), 20_000_000_000), ("qwen3.8:27b".to_string(), 17_000_000_000), ("qwen3.8:70b".to_string(), 42_000_000_000)];
        assert_eq!(pick_model(&m, "").as_deref(), Some("qwen3.8:27b"));
        assert_eq!(pick_model(&m, "gemma4:31b").as_deref(), Some("gemma4:31b"));
        assert_eq!(pick_model(&m, "nothere"), None);
        assert_eq!(pick_model(&m[..1], ""), None);
        assert_eq!(parse_tags(r#"{"models":[{"name":"a:1b","size":5}]}"#).unwrap(), vec![("a:1b".to_string(), 5)]);
    }

    #[test]
    fn chat_answers() {
        let r = r#"{"model":"x","message":{"role":"assistant","content":"<think>hmm</think>\n{\"facts\":[{\"text\":\"Revenue 10\",\"page\":3}]}"},"done":true}"#;
        assert_eq!(parse_chat(r).unwrap()["facts"][0]["page"], 3);
        assert!(parse_chat(r#"{"error":"model not found"}"#).is_err());
        assert!(parse_chat(r#"{"message":{"content":"no json here"}}"#).is_err());
        let b = chat_body("m", "s", "u", &json!({"type":"object"}), 8192);
        assert_eq!(b["options"]["num_ctx"], 8192);
        assert_eq!(b["messages"][1]["content"], "u");
    }
}
