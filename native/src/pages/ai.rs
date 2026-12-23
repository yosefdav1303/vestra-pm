//! Where an Assistant question goes: the provider, its address, its model and its key.

use crate::App;

/// The keyring service the Tauri app stores provider keys under.
const SERVICE: &str = if cfg!(feature = "dev-install") { "Vestra Dev AI" } else { "Vestra AI" };
/// The keyring account of Settings → Other provider.
pub const CUSTOM_KEY: &str = "custom-provider";
/// The keyring account binding `CUSTOM_KEY` to the URL the user saved it for.
const CUSTOM_URL: &str = "custom-provider-url";
pub const CHOICE: &str = "ai.choice";

/// A provider with a card of its own in Settings.
pub struct Maker {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub key_label: &'static str,
    pub key_url: &'static str,
    pub model: &'static str,
}

pub const MAKERS: [Maker; 3] = [
    Maker {
        id: "chatgpt",
        name: "ChatGPT",
        kind: "openai",
        key_label: "OpenAI API key",
        key_url: "https://platform.openai.com/api-keys",
        model: "gpt-4o-mini",
    },
    Maker {
        id: "claude",
        name: "Claude",
        kind: "anthropic",
        key_label: "Anthropic API key",
        key_url: "https://console.anthropic.com/settings/keys",
        model: "claude-sonnet-4-5",
    },
    Maker {
        id: "antigravity",
        name: "Antigravity",
        kind: "google",
        key_label: "Gemini API key",
        key_url: "https://aistudio.google.com/apikey",
        model: "gemini-2.5-flash",
    },
];

/// Kinds of Other provider: id, name, model and address it starts with.
pub const KINDS: [(&str, &str, &str, &str); 4] = [
    (
        "openai",
        "OpenAI",
        "gpt-4o-mini",
        "https://api.openai.com/v1",
    ),
    (
        "anthropic",
        "Anthropic",
        "claude-sonnet-4-5",
        "https://api.anthropic.com/v1",
    ),
    (
        "google",
        "Google",
        "gemini-2.0-flash",
        "https://generativelanguage.googleapis.com/v1beta",
    ),
    ("ollama", "Ollama", "llama3.1", "http://localhost:11434"),
];

pub fn kind_base(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(id, ..)| *id == kind)
        .map_or(KINDS[0].3, |(.., url)| *url)
}

pub fn model_setting(maker: &str) -> String {
    format!("ai.model.{maker}")
}

/// The subscription model is separate because its ids come from the agent,
/// while `ai.model.*` is the editable model used with an API key.
pub fn subscription_model_setting(maker: &str) -> String {
    format!("ai.subscription.model.{maker}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub name: String,
    pub kind: String,
    pub base: String,
    pub model: String,
    pub key: Option<String>,
    /// Context window tokens when the provider or model metadata says it.
    pub context_size: Option<u64>,
}

fn entry(account: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account).map_err(|error| error.to_string())
}

pub fn key(account: &str) -> Result<Option<String>, String> {
    match entry(account)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn save_key(account: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key is empty".to_owned());
    }
    entry(account)?
        .set_password(key)
        .map_err(|error| error.to_string())
}

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return trimmed.to_owned();
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    format!(
        "{}://{}{}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase(),
        path
    )
}

pub fn save_custom_url(url: &str) -> Result<(), String> {
    let normalized = normalize_url(url);
    if normalized.is_empty() {
        return Err("Provider URL is not valid".to_owned());
    }
    save_key(CUSTOM_URL, &normalized)
}

pub fn save_custom_key(url: &str, secret: &str) -> Result<(), String> {
    save_key(CUSTOM_KEY, secret)?;
    save_custom_url(url)
}

/// Returns the saved custom provider key only when `base` matches the URL bound in the keyring.
pub fn custom_key_for(base: &str) -> Result<Option<String>, String> {
    let Some(secret) = key(CUSTOM_KEY)? else {
        return Ok(None);
    };
    let Some(bound) = key(CUSTOM_URL)? else {
        return Ok(None);
    };
    Ok((normalize_url(&bound) == normalize_url(base)).then_some(secret))
}

/// A key leaves this computer only over HTTPS; plain HTTP is for a provider on this computer.
pub fn safe(base: &str, keyed: bool) -> Result<(), String> {
    let base = base.trim();
    let rest = if let Some(rest) = base.strip_prefix("https://") {
        return if rest.is_empty() {
            Err("Provider URL is not valid".to_owned())
        } else {
            Ok(())
        };
    } else if let Some(rest) = base.strip_prefix("http://") {
        rest
    } else {
        return Err("Provider URL must use HTTP or HTTPS".to_owned());
    };
    let host = rest.split('/').next().unwrap_or_default();
    let host = if let Some(inner) = host.strip_prefix('[') {
        inner.split(']').next().unwrap_or_default()
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    if host.is_empty() {
        return Err("Provider URL is not valid".to_owned());
    }
    if keyed && !matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return Err("API keys require HTTPS or a loopback provider URL".to_owned());
    }
    Ok(())
}

/// Conservative context sizes for common first-party models. Router metadata is preferred;
/// these cover provider lists that do not report a window.
pub fn known_context_size(kind: &str, model: &str) -> Option<u64> {
    let model = model.to_ascii_lowercase();
    if kind == "google" && model.contains("gemini") {
        return Some(1_000_000);
    }
    if kind == "anthropic" && model.contains("claude") {
        return Some(200_000);
    }
    if kind == "openai" && model.starts_with("gpt-4o") {
        return Some(128_000);
    }
    if kind == "ollama" && model.starts_with("llama3.1") {
        return Some(128_000);
    }
    None
}

/// The provider the Assistant uses now: the chosen card, else Other provider; `None` is local mode.
pub fn route(s: &App) -> Result<Option<Route>, String> {
    let choice = s.chat.provider.as_str();
    if let Some(maker) = MAKERS.iter().find(|maker| maker.id == choice) {
        let Some(key) = key(maker.id)? else {
            return Ok(None);
        };
        let model = s
            .store
            .setting(&model_setting(maker.id))
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| maker.model.to_owned());
        let context_size = known_context_size(maker.kind, &model);
        return Ok(Some(Route {
            name: maker.name.to_owned(),
            kind: maker.kind.to_owned(),
            base: kind_base(maker.kind).to_owned(),
            model,
            key: Some(key),
            context_size,
        }));
    }
    if !choice.is_empty() {
        return Ok(None);
    }
    let Some(kind) = s.store.setting("provider.kind") else {
        return Ok(None);
    };
    let base = s.store.setting("provider.url").unwrap_or_default();
    let key = custom_key_for(&base)?;
    if key.is_none() && kind != "ollama" {
        return Ok(None);
    }
    safe(&base, true)?;
    let model = s.store.setting("provider.model").unwrap_or_default();
    let context_size = s
        .store
        .setting("provider.context")
        .and_then(|size| size.parse::<u64>().ok())
        .filter(|size| *size > 0)
        .or_else(|| known_context_size(&kind, &model));
    Ok(Some(Route {
        name: s.store.setting("provider.name").unwrap_or_default(),
        kind,
        base,
        model,
        key,
        context_size,
    }))
}

/// The request body and where it goes, per kind (the shapes `src-tauri/src/ai.rs` sends).
pub fn request(route: &Route, system: &str, prompt: &str) -> (String, serde_json::Value) {
    let base = route.base.trim().trim_end_matches('/');
    let model = route.model.as_str();
    match route.kind.as_str() {
        "anthropic" => (
            format!("{base}/messages"),
            serde_json::json!({ "model": model, "max_tokens": 4096, "system": system, "messages": [{ "role": "user", "content": prompt }] }),
        ),
        "google" => (
            format!("{base}/models/{model}:generateContent"),
            serde_json::json!({ "systemInstruction": { "parts": [{ "text": system }] }, "contents": [{ "role": "user", "parts": [{ "text": prompt }] }] }),
        ),
        kind => (
            if kind == "ollama" {
                format!("{base}/v1/chat/completions")
            } else {
                format!("{base}/chat/completions")
            },
            serde_json::json!({ "model": model, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": prompt }] }),
        ),
    }
}

/// Tokens the provider says the answer cost, when it says.
pub fn tokens_used(kind: &str, data: &serde_json::Value) -> Option<u64> {
    match kind {
        "anthropic" => {
            let usage = &data["usage"];
            Some(usage["input_tokens"].as_u64()? + usage["output_tokens"].as_u64()?)
        }
        "google" => data["usageMetadata"]["totalTokenCount"].as_u64(),
        "ollama" => Some(data["prompt_eval_count"].as_u64()? + data["eval_count"].as_u64()?),
        _ => data["usage"]["total_tokens"].as_u64(),
    }
}

pub fn answer_text(kind: &str, data: &serde_json::Value) -> String {
    let parts = match kind {
        "anthropic" => data["content"].as_array(),
        "google" => data["candidates"][0]["content"]["parts"].as_array(),
        _ => {
            return data["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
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

/// Adds pictures to the user's turn, in the shape each kind of provider reads.
pub fn picture(kind: &str, body: &mut serde_json::Value, images: &[crate::acp::AiImageInput]) {
    if images.is_empty() {
        return;
    }
    let images = images.iter().take(4);
    match kind {
        "anthropic" => {
            let words = body["messages"][0]["content"].take();
            let mut parts = vec![serde_json::json!({ "type": "text", "text": words })];
            parts.extend(images.map(|image| serde_json::json!({ "type": "image", "source": { "type": "base64", "media_type": image.mime_type, "data": image.data } })));
            body["messages"][0]["content"] = parts.into();
        }
        "google" => {
            if let Some(parts) = body["contents"][0]["parts"].as_array_mut() {
                parts.extend(images.map(|image| serde_json::json!({ "inline_data": { "mime_type": image.mime_type, "data": image.data } })));
            }
        }
        _ => {
            let words = body["messages"][1]["content"].take();
            let mut parts = vec![serde_json::json!({ "type": "text", "text": words })];
            parts.extend(images.map(|image| serde_json::json!({ "type": "image_url", "image_url": { "url": format!("data:{};base64,{}", image.mime_type, image.data) } })));
            body["messages"][1]["content"] = parts.into();
        }
    }
}

pub fn send(
    route: &Route,
    system: &str,
    prompt: &str,
    images: &[crate::acp::AiImageInput],
) -> Result<(String, Option<u64>), String> {
    let (url, mut body) = request(route, system, prompt);
    picture(&route.kind, &mut body, images);
    let mut call = ureq::post(&url).timeout(std::time::Duration::from_secs(120));
    if let Some(key) = &route.key {
        call = match route.kind.as_str() {
            "anthropic" => call
                .set("x-api-key", key)
                .set("anthropic-version", "2023-06-01"),
            "google" => call.set("x-goog-api-key", key),
            _ => call.set("authorization", &format!("Bearer {key}")),
        };
    }
    let data: serde_json::Value = match call.send_json(body) {
        Ok(response) => response.into_json().map_err(|error| error.to_string())?,
        Err(ureq::Error::Status(code, response)) => {
            let data: serde_json::Value = response.into_json().unwrap_or_default();
            let message = data["error"]["message"].as_str().or(data["error"].as_str());
            return Err(
                message.map_or_else(|| format!("Provider returned HTTP {code}"), str::to_owned)
            );
        }
        Err(error) => return Err(error.to_string()),
    };
    let tokens = tokens_used(&route.kind, &data);
    Some(answer_text(&route.kind, &data))
        .filter(|text| !text.is_empty())
        .map(|text| (text, tokens))
        .ok_or_else(|| "Provider returned no text.".to_owned())
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
