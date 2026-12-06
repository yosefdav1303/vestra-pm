//! Sambungan AI untuk Assistant.
//!
//! Dua jalur per penyedia:
//! - langganan: lewat agen ACP resmi penyedia (lihat `ai_acp`). Vestra tidak
//!   pernah melihat kredensial langganannya.
//! - API key: disimpan di penyimpanan kredensial OS (Windows Credential
//!   Manager), tidak di SQLite dan tidak dikirim balik ke renderer.

use crate::ai_acp::{self, AiAnswer, AiImageInput, AiStatus};
use crate::ai_usage::{self, AiUsage};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, Runtime};

const SERVICE: &str = "Vestra AI";
const PROVIDERS: [&str; 3] = ["chatgpt", "claude", "antigravity"];

#[derive(Serialize)]
pub struct AiConnection {
    pub id: String,
    /// Agen ACP penyedia sudah terpasang lewat tombol Install.
    pub installed: bool,
    /// Program penyedia ini sudah ada di komputer, di luar Vestra.
    pub detected: bool,
    /// Pemasangan sedang berjalan.
    pub installing: bool,
    /// Persen unduhan selama pemasangan, bila penyedia melaporkannya.
    pub install_percent: Option<u8>,
    /// Login di browser sedang ditunggu.
    pub signing_in: bool,
    /// Jalur langganan bisa dipasang di komputer ini.
    pub supported: bool,
    /// Pemasangan butuh Node.js yang belum ada.
    pub needs_node: bool,
    pub has_key: bool,
}

fn known(provider: &str) -> Result<(), String> {
    if PROVIDERS.contains(&provider) {
        Ok(())
    } else {
        Err("Unknown AI provider".to_string())
    }
}

fn entry(provider: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, provider).map_err(|error| error.to_string())
}

fn read_key(provider: &str) -> Result<Option<String>, String> {
    match entry(provider)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn ai_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("ai"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn ai_connections<R: Runtime>(app: AppHandle<R>) -> Result<Vec<AiConnection>, String> {
    let root = ai_root(&app)?;
    let node = ai_acp::has_node();
    Ok(PROVIDERS
        .iter()
        .map(|provider| AiConnection {
            id: provider.to_string(),
            // Folder yang masih ditulis npm belum dihitung terpasang.
            installed: !ai_acp::installing(provider) && ai_acp::installed(&root, provider),
            detected: ai_acp::detected(provider),
            installing: ai_acp::installing(provider),
            install_percent: ai_acp::install_percent(provider),
            signing_in: ai_acp::signing_in(provider),
            supported: ai_acp::supported(provider),
            needs_node: *provider != "antigravity" && !node,
            has_key: matches!(read_key(provider), Ok(Some(_))),
        })
        .collect())
}

#[tauri::command]
pub async fn ai_install<R: Runtime>(app: AppHandle<R>, provider: String) -> Result<(), String> {
    known(&provider)?;
    ai_acp::install(ai_root(&app)?, provider).await
}

#[tauri::command]
pub async fn ai_login<R: Runtime>(app: AppHandle<R>, provider: String) -> Result<(), String> {
    known(&provider)?;
    let root = ai_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || ai_acp::login(&root, &provider))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn ai_cancel_login(provider: String) -> Result<(), String> {
    known(&provider)?;
    ai_acp::cancel_login(Some(&provider));
    Ok(())
}

#[tauri::command]
pub fn ai_finish_sign_in(provider: String) {
    ai_acp::finish_sign_in(&provider);
}

#[tauri::command]
pub fn ai_sign_in_waiting(provider: String) -> bool {
    ai_acp::sign_in_waiting(&provider)
}

#[tauri::command]
pub fn ai_sign_in_prompt(provider: String) -> ai_acp::SignInPrompt {
    ai_acp::sign_in_prompt(&provider)
}

#[tauri::command]
pub async fn ai_deliver_auth_redirect(url: String) -> Result<u16, String> {
    ai_acp::deliver_auth_redirect(&url).await
}

/// Login dan daftar model sebuah penyedia yang sudah terpasang.
#[tauri::command]
pub async fn ai_status<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
) -> Result<AiStatus, String> {
    known(&provider)?;
    let root = ai_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || ai_acp::status(&root, &provider))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn ai_save_key(provider: String, key: String) -> Result<(), String> {
    known(&provider)?;
    let key = key.trim();
    if key.is_empty() {
        return Err("API key is empty".to_string());
    }
    entry(&provider)?
        .set_password(key)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn ai_delete_key(provider: String) -> Result<(), String> {
    known(&provider)?;
    match entry(&provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

const CUSTOM_KEY_PROVIDER: &str = "custom-provider";

/// API key custom/OpenAI-compatible milik Settings → Other provider.
#[tauri::command]
pub fn ai_custom_save_key(key: String) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key is empty".to_string());
    }
    entry(CUSTOM_KEY_PROVIDER)?
        .set_password(key)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn ai_custom_key() -> Result<Option<String>, String> {
    read_key(CUSTOM_KEY_PROVIDER)
}

#[tauri::command]
pub fn ai_custom_delete_key() -> Result<(), String> {
    match entry(CUSTOM_KEY_PROVIDER)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// Daftar model provider custom, diambil dari backend supaya tidak terkena CORS WebView.
#[tauri::command]
pub async fn ai_custom_models(
    kind: String,
    url: String,
    key: Option<String>,
) -> Result<Vec<String>, String> {
    let base = reqwest::Url::parse(url.trim()).map_err(|_| "Provider URL is not valid")?;
    if !matches!(base.scheme(), "http" | "https") {
        return Err("Provider URL must use HTTP or HTTPS".to_string());
    }
    let root = base.as_str().trim_end_matches('/');
    let path = if kind == "ollama" { "api/tags" } else { "models" };
    let endpoint = reqwest::Url::parse(&format!("{root}/{path}"))
        .map_err(|error| error.to_string())?;
    let has_key = key.as_deref().is_some_and(|value| !value.trim().is_empty());
    if has_key && base.scheme() == "http" {
        let loopback = matches!(
            base.host_str(),
            Some("localhost" | "127.0.0.1" | "::1")
        );
        if !loopback {
            return Err("API keys require HTTPS or a loopback provider URL".to_string());
        }
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client.get(endpoint);
    if let Some(key) = key.filter(|value| !value.trim().is_empty()) {
        request = match kind.as_str() {
            "anthropic" => request
                .header("x-api-key", key.trim())
                .header("anthropic-version", "2023-06-01"),
            "google" => request.header("x-goog-api-key", key.trim()),
            _ => request.bearer_auth(key.trim()),
        };
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let data: serde_json::Value = response.json().await.map_err(|error| error.to_string())?;
    let rows = if kind == "ollama" {
        data["models"].as_array()
    } else {
        data["data"].as_array().or_else(|| data["models"].as_array())
    };
    let mut models = rows
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    if kind == "google" {
                        let methods = item["supportedGenerationMethods"].as_array()?;
                        if !methods.iter().any(|method| method.as_str() == Some("generateContent")) {
                            return None;
                        }
                    }
                    item["id"]
                        .as_str()
                        .or_else(|| item["name"].as_str())
                        .map(|value| value.trim_start_matches("models/").to_string())
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    models.sort();
    models.dedup();
    Ok(models)
}

fn api_text(provider: &str, data: &serde_json::Value) -> String {
    let parts = match provider {
        "claude" => data["content"].as_array(),
        "antigravity" => data["candidates"][0]["content"]["parts"].as_array(),
        _ => {
            return data["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        }
    };
    parts
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

async fn run_api(
    provider: &str,
    model: &str,
    system: &str,
    prompt: &str,
    images: &[AiImageInput],
) -> Result<AiAnswer, String> {
    let key = read_key(provider)?.ok_or("No API key saved for this provider")?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())?;
    let openai_content = if images.is_empty() {
        serde_json::json!(prompt)
    } else {
        let mut parts = vec![serde_json::json!({ "type": "text", "text": prompt })];
        for image in images.iter().take(4) {
            parts.push(serde_json::json!({
                "type": "image_url",
                "image_url": { "url": format!("data:{};base64,{}", image.mime_type, image.data) },
            }));
        }
        serde_json::json!(parts)
    };
    let claude_content = if images.is_empty() {
        serde_json::json!(prompt)
    } else {
        let mut parts = vec![serde_json::json!({ "type": "text", "text": prompt })];
        for image in images.iter().take(4) {
            parts.push(serde_json::json!({
                "type": "image",
                "source": { "type": "base64", "media_type": image.mime_type, "data": image.data },
            }));
        }
        serde_json::json!(parts)
    };
    let mut google_parts = vec![serde_json::json!({ "text": prompt })];
    for image in images.iter().take(4) {
        google_parts.push(serde_json::json!({
            "inline_data": { "mime_type": image.mime_type, "data": image.data },
        }));
    }
    let request = match provider {
        "claude" => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&serde_json::json!({
                "model": model,
                "max_tokens": 4096,
                "system": system,
                "messages": [{ "role": "user", "content": claude_content }],
            })),
        "antigravity" => client
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ))
            .header("x-goog-api-key", &key)
            .json(&serde_json::json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": google_parts }],
            })),
        _ => client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(&key)
            .json(&serde_json::json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": openai_content },
                ],
            })),
    };
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    let data: serde_json::Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        let message = data["error"]["message"]
            .as_str()
            .or_else(|| data["error"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Provider returned HTTP {}", status.as_u16()));
        return Err(message);
    }
    let text = api_text(provider, &data);
    if text.is_empty() {
        return Err("Provider returned no text.".to_string());
    }
    Ok(AiAnswer {
        text,
        tokens: api_tokens(provider, &data),
        ..AiAnswer::default()
    })
}

/// Token yang ditagihkan penyedia untuk satu permintaan API key.
fn api_tokens(provider: &str, data: &serde_json::Value) -> Option<u64> {
    match provider {
        "claude" => {
            let usage = &data["usage"];
            Some(usage["input_tokens"].as_u64()? + usage["output_tokens"].as_u64()?)
        }
        "antigravity" => data["usageMetadata"]["totalTokenCount"].as_u64(),
        _ => data["usage"]["total_tokens"].as_u64(),
    }
}

/// Hangatkan proses dan sesi ACP provider langganan di background.
#[tauri::command]
pub async fn ai_prewarm<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
    model: String,
    reasoning: Option<String>,
) -> Result<(), String> {
    known(&provider)?;
    let root = ai_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        ai_acp::prewarm(
            &root,
            &provider,
            &model,
            reasoning.as_deref().unwrap_or("off"),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Batas langganan penyedia (persen terpakai dan waktu reset), dibaca dari
/// program resminya.
#[tauri::command]
pub async fn ai_usage<R: Runtime>(app: AppHandle<R>, provider: String) -> Result<AiUsage, String> {
    known(&provider)?;
    let root = ai_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || ai_usage::read(&root, &provider))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn ai_ask<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
    via: String,
    model: String,
    system: String,
    prompt: String,
    stream_id: Option<String>,
    images: Option<Vec<AiImageInput>>,
    reasoning: Option<String>,
) -> Result<AiAnswer, String> {
    known(&provider)?;
    // Gemini menampilkan nama model sebagai "models/<nama>".
    let model = model.trim().trim_start_matches("models/").to_string();
    if !model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._:/[]".contains(c))
    {
        return Err("Model name has unsupported characters".to_string());
    }
    if via == "subscription" {
        let root = ai_root(&app)?;
        let full = format!("{system}\n\n{prompt}");
        let stream_app = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let stream = stream_id.filter(|id| !id.is_empty()).map(|id| {
                Box::new(move |kind: ai_acp::StreamChunkKind, text: &str| {
                    let _ = stream_app.emit(
                        "vestra-ai-chunk",
                        serde_json::json!({ "id": id, "kind": kind.as_str(), "text": text }),
                    );
                }) as Box<ai_acp::StreamHandler>
            });
            ai_acp::ask_stream(
                &root,
                &provider,
                &model,
                reasoning.as_deref().unwrap_or("off"),
                &full,
                &images.unwrap_or_default(),
                stream,
            )
        })
        .await
        .map_err(|error| error.to_string())?;
    }
    if model.is_empty() {
        return Err("Choose a model first".to_string());
    }
    run_api(
        &provider,
        &model,
        &system,
        &prompt,
        &images.unwrap_or_default(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_answer_text_per_provider() {
        let openai = serde_json::json!({ "choices": [{ "message": { "content": "a" } }] });
        let claude = serde_json::json!({ "content": [{ "text": "b" }, { "text": "c" }] });
        let gemini =
            serde_json::json!({ "candidates": [{ "content": { "parts": [{ "text": "d" }] } }] });
        assert_eq!(api_text("chatgpt", &openai), "a");
        assert_eq!(api_text("claude", &claude), "b\nc");
        assert_eq!(api_text("antigravity", &gemini), "d");
    }

    #[test]
    fn reads_billed_tokens_per_provider() {
        let openai = serde_json::json!({ "usage": { "total_tokens": 30 } });
        let claude = serde_json::json!({ "usage": { "input_tokens": 12, "output_tokens": 8 } });
        let gemini = serde_json::json!({ "usageMetadata": { "totalTokenCount": 7 } });
        assert_eq!(api_tokens("chatgpt", &openai), Some(30));
        assert_eq!(api_tokens("claude", &claude), Some(20));
        assert_eq!(api_tokens("antigravity", &gemini), Some(7));
        assert_eq!(api_tokens("chatgpt", &serde_json::json!({})), None);
    }

    #[test]
    fn rejects_unknown_providers() {
        assert!(known("claude").is_ok());
        assert!(known("other").is_err());
    }
}
