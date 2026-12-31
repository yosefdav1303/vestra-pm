//! Where an Assistant question goes: the provider, its address, its model and its key.

use crate::App;
use crate::bots::ModelRef;
use crate::i18n::t;

/// The keyring service the Tauri app stores provider keys under.
const SERVICE: &str = if cfg!(feature = "dev-install") {
    "Vestra Dev AI"
} else {
    "Vestra AI"
};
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
    // Tests must not read the keys of whoever runs them.
    if cfg!(test) {
        return Ok(None);
    }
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

/// The model chosen in Settings, which Notch uses too: the chosen card, else Other provider.
pub fn shared(s: &App) -> Option<ModelRef> {
    let choice = s.set.ai.choice.as_str();
    let saved = |key: &str| s.store.setting(key).unwrap_or_default();
    if let Some(index) = super::settings_sub::chosen(choice) {
        let provider = MAKERS[index].id;
        return Some(ModelRef {
            provider: provider.to_owned(),
            via: "subscription".to_owned(),
            model: saved(&subscription_model_setting(provider)),
            base: None,
        });
    }
    if let Some(maker) = MAKERS.iter().find(|maker| maker.id == choice) {
        return Some(ModelRef {
            provider: maker.id.to_owned(),
            via: "key".to_owned(),
            model: Some(saved(&model_setting(maker.id)))
                .filter(|model| !model.trim().is_empty())
                .unwrap_or_else(|| maker.model.to_owned()),
            base: None,
        });
    }
    if !choice.is_empty() {
        return None;
    }
    s.store.setting("provider.kind").map(|_| ModelRef {
        provider: "custom".to_owned(),
        via: "custom".to_owned(),
        model: saved("provider.model"),
        base: Some(saved("provider.url")),
    })
}

/// The model bots answer with until they get one of their own: the choice from Settings, once
/// it is set up far enough to answer. A signed-out account still counts, so the user hears
/// that it must be connected again.
pub fn default_model(s: &App) -> Option<ModelRef> {
    let to = shared(s)?;
    let form = &s.set.ai;
    let ready = match to.via.as_str() {
        "subscription" => true,
        "key" => {
            let index = MAKERS.iter().position(|maker| maker.id == to.provider);
            form.unread || index.is_some_and(|index| form.holds_key(index))
        }
        _ => !to.model.trim().is_empty() && (form.unread || super::settings_ai::custom_ready(s)),
    };
    ready.then_some(to)
}

/// Whether a custom reference still names the address saved in Settings.
pub fn same_base(s: &App, to: &ModelRef) -> bool {
    let saved = s.store.setting("provider.url").unwrap_or_default();
    to.base
        .as_deref()
        .is_some_and(|base| normalize_url(base) == normalize_url(&saved))
}

/// The route of the choice in Settings; `None` is local mode.
pub fn route(s: &App) -> Result<Option<Route>, String> {
    shared(s).map_or(Ok(None), |to| route_to(s, &to))
}

/// Where a chosen model answers. `None` when its key or address is gone, or when it answers
/// through a subscription. It never falls back to another provider.
pub fn route_to(s: &App, to: &ModelRef) -> Result<Option<Route>, String> {
    if to.via == "key" {
        let Some(maker) = MAKERS.iter().find(|maker| maker.id == to.provider) else {
            return Ok(None);
        };
        let Some(key) = key(maker.id)? else {
            return Ok(None);
        };
        return Ok(Some(Route {
            name: maker.name.to_owned(),
            kind: maker.kind.to_owned(),
            base: kind_base(maker.kind).to_owned(),
            context_size: known_context_size(maker.kind, &to.model),
            model: to.model.clone(),
            key: Some(key),
        }));
    }
    if to.via != "custom" || !same_base(s, to) {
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
    let context_size = if s.store.setting("provider.model").as_ref() == Some(&to.model) {
        s.store
            .setting("provider.context")
            .and_then(|size| size.parse::<u64>().ok())
    } else {
        super::settings_models::saved_models(s)
            .iter()
            .find(|held| held.id == to.model)
            .and_then(|held| held.context)
    }
    .filter(|size| *size > 0)
    .or_else(|| known_context_size(&kind, &to.model));
    Ok(Some(Route {
        name: s.store.setting("provider.name").unwrap_or_default(),
        kind,
        base,
        model: to.model.clone(),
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

/// A failed connection in words; a host that has no address gets its own message.
fn unreachable(error: &ureq::Transport) -> String {
    let host = error
        .url()
        .filter(|_| error.kind() == ureq::ErrorKind::Dns)
        .and_then(|url| url.host_str());
    match host {
        Some(host) => t("Could not find {host}. Check your internet connection or the provider address in Settings, then try again.")
            .replace("{host}", host),
        None => error.to_string(),
    }
}

pub fn reported_usage(kind: &str, data: &serde_json::Value) -> crate::bots::routine_models::TokenUsage {
    use crate::bots::routine_models::TokenUsage;
    let (input, output) = match kind {
        "anthropic" => {
            let usage = &data["usage"];
            let input = usage["input_tokens"].as_u64().and_then(|n| n.checked_add(usage["cache_read_input_tokens"].as_u64().unwrap_or(0))?.checked_add(usage["cache_creation_input_tokens"].as_u64().unwrap_or(0)));
            (input,usage["output_tokens"].as_u64())
        }
        "google" => {
            let usage = &data["usageMetadata"];
            let input = usage["promptTokenCount"].as_u64();
            let candidates = usage["candidatesTokenCount"].as_u64();
            let output = match usage["thoughtsTokenCount"].as_u64() {
                Some(thoughts) => candidates.and_then(|n| n.checked_add(thoughts)),
                None => candidates.filter(|n| input.and_then(|i| i.checked_add(*n)) == usage["totalTokenCount"].as_u64()),
            };
            (input,output)
        }
        "ollama" => (data["prompt_eval_count"].as_u64(),data["eval_count"].as_u64()),
        _ => (data["usage"]["prompt_tokens"].as_u64(),data["usage"]["completion_tokens"].as_u64()),
    };
    let total=if kind=="anthropic"{input.and_then(|i|i.checked_add(output?))}else{tokens_used(kind,data)};
    TokenUsage { input, output, total }
}

pub fn send(
    route: &Route,
    system: &str,
    prompt: &str,
    images: &[crate::acp::AiImageInput],
) -> Result<(String, Option<u64>), String> {
    send_detail(route,system,prompt,images).map(|(text,usage)| (text,usage.total))
}

pub fn send_detail(
    route: &Route,
    system: &str,
    prompt: &str,
    images: &[crate::acp::AiImageInput],
) -> Result<(String, crate::bots::routine_models::TokenUsage), String> {
    send_detail_impl(route,system,prompt,images,false)
}

/// Group consent binds the exact configured API endpoint, never a redirect
/// destination. No image, file or ordinary conversation context is sent.
pub(super) fn group_send_detail(route:&Route,system:&str,prompt:&str)->Result<(String,crate::bots::routine_models::TokenUsage),String>{
    send_detail_impl(route,system,prompt,&[],true)
}
fn send_detail_impl(
    route:&Route,system:&str,prompt:&str,images:&[crate::acp::AiImageInput],strict_endpoint:bool,
)->Result<(String,crate::bots::routine_models::TokenUsage),String>{
    let (url, mut body) = request(route, system, prompt);
    picture(&route.kind, &mut body, images);
    let mut call = if strict_endpoint {
        ureq::AgentBuilder::new().redirects(0).build().post(&url)
    } else {ureq::post(&url)}.timeout(std::time::Duration::from_secs(120));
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
            // The code tells a full model from a wrong key when the message does not.
            return Err(match message {
                Some(message) => format!("{message} (HTTP {code})"),
                None => format!("Provider returned HTTP {code}"),
            });
        }
        Err(ureq::Error::Transport(error)) => return Err(unreachable(&error)),
    };
    // Some gateways send an error with the status of a success.
    if let Some(message) = data["error"]["message"].as_str().filter(|_| answer_text(&route.kind, &data).is_empty()) {
        return Err(message.to_owned());
    }
    let tokens = reported_usage(&route.kind, &data);
    Some(answer_text(&route.kind, &data))
        .filter(|text| !text.is_empty())
        .map(|text| (text, tokens))
        .ok_or_else(|| EMPTY.to_owned())
}

/// Workflow input and output are explicitly reviewed. No redirects, images, tools,
/// history, external retrieval or retry; a failed request has unknown usage.
pub(super) fn send_workflow(route:&Route, system:&str, prompt:&str, timeout:std::time::Duration)
    ->Result<(String,crate::bots::routine_models::TokenUsage),String>{
    use std::io::Read;
    if timeout.is_zero(){return Err("Workflow deadline elapsed".into());}
    let (url,mut body)=request(route,system,prompt);
    // Ask the exact provider for a bounded completion; also enforce the response
    // byte/character limits independently, since a provider may ignore a cap.
    match route.kind.as_str(){
        "google"=>body["generationConfig"]=serde_json::json!({"maxOutputTokens":2048}),
        "openai"=>body["max_completion_tokens"]=serde_json::json!(2048),
        _=>body["max_tokens"]=serde_json::json!(2048),
    }
    let client=ureq::AgentBuilder::new().redirects(0).timeout(timeout).build();
    let mut call=client.post(&url).timeout(timeout);
    if let Some(key)=&route.key{
        call=match route.kind.as_str(){
            "anthropic"=>call.set("x-api-key",key).set("anthropic-version","2023-06-01"),
            "google"=>call.set("x-goog-api-key",key),
            _=>call.set("authorization",&format!("Bearer {key}")),
        };
    }
    let response=call.send_json(body).map_err(|_|"Selected workflow model failed; usage unknown")?;
    if !(200..300).contains(&response.status()){return Err("Selected workflow model returned no successful response".into());}
    let mut bytes=Vec::new();
    response.into_reader().take(262145).read_to_end(&mut bytes).map_err(|_|"Workflow response unavailable")?;
    if bytes.len()>262144{return Err("Workflow response exceeds limit".into());}
    let data:serde_json::Value=serde_json::from_slice(&bytes).map_err(|_|"Invalid workflow response")?;
    let answer=answer_text(&route.kind,&data);
    if answer.trim().is_empty()||answer.len()>super::canvas_workflow::MAX_INPUT{return Err("Workflow response is empty or exceeds review limit".into());}
    Ok((answer,reported_usage(&route.kind,&data)))
}

/// The error when a provider answers without a word, which some do when they only thought.
pub(super) const EMPTY: &str = "Provider returned no text.";

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
