//! The models an Other provider offers, read from its URL a moment after the form settles.

use std::sync::Mutex;

use rune::{El, Tx, row};
use rune_kit::Kit;
use serde_json::Value;

use super::ai;
use super::settings::chip;
use crate::App;

const SHOWN: usize = 14;

/// Provider kind and base URL the models belong to.
type Pair = (String, String);

/// A model id and, when the provider says it, its context window in tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub context: Option<u64>,
}

fn token_count(value: &Value) -> Option<u64> {
    if let Some(count) = value.as_u64() {
        return (count > 0).then_some(count);
    }
    let text = value.as_str()?.trim().to_ascii_lowercase();
    let multiplier = if text.ends_with('m') {
        1_000_000
    } else if text.ends_with('k') {
        1_000
    } else {
        1
    };
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()?.checked_mul(multiplier)
}

/// Context-window fields used by OpenRouter, Google, and OpenAI-compatible routers.
fn context_size(item: &Value) -> Option<u64> {
    const KEYS: [&str; 9] = [
        "context_length",
        "context_window",
        "contextWindow",
        "context_window_tokens",
        "context_size",
        "max_context_tokens",
        "max_input_tokens",
        "input_token_limit",
        "inputTokenLimit",
    ];
    for key in KEYS {
        if let Some(count) = token_count(&item[key]) {
            return Some(count);
        }
    }
    for parent in ["top_provider", "limits", "metadata"] {
        for key in KEYS {
            if let Some(count) = token_count(&item[parent][key]) {
                return Some(count);
            }
        }
    }
    None
}

#[derive(Default)]
pub enum Models {
    #[default]
    Idle,
    Due(Pair, f64),
    Asking(Pair),
    Found(Pair, Vec<ModelInfo>),
}

impl Models {
    fn pair(&self) -> Option<&Pair> {
        match self {
            Models::Idle => None,
            Models::Due(pair, _) | Models::Asking(pair) | Models::Found(pair, _) => Some(pair),
        }
    }
}

static FOUND: Mutex<Option<(Pair, Vec<ModelInfo>)>> = Mutex::new(None);

/// Writes the fetched list so the Assistant's model picker can offer it, keyed by the
/// endpoint it came from.
fn persist(s: &mut App, pair: &Pair, list: &[ModelInfo]) {
    let value = serde_json::json!({
        "kind": pair.0,
        "url": pair.1,
        "models": list.iter().map(|model| {
            serde_json::json!({"id": model.id, "context": model.context})
        }).collect::<Vec<_>>(),
    })
    .to_string();
    s.store
        .write(move |connection| vestra_core::write_setting(connection, "provider.models", &value));
}

/// The models last fetched for the provider the settings name now, or nothing when the form
/// has moved to another endpoint since.
pub fn saved_models(s: &App) -> Vec<ModelInfo> {
    let Some(stored) = s.store.setting("provider.models") else {
        return Vec::new();
    };
    let Ok(data) = serde_json::from_str::<Value>(&stored) else {
        return Vec::new();
    };
    let kind = s.store.setting("provider.kind").unwrap_or_default();
    let url = s.store.setting("provider.url").unwrap_or_default();
    let matches = data["kind"].as_str() == Some(kind.as_str())
        && same_endpoint(data["url"].as_str().unwrap_or_default(), &url);
    if !matches {
        return Vec::new();
    }
    data["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(ModelInfo {
                id: item["id"].as_str()?.to_owned(),
                context: item["context"].as_u64().filter(|size| *size > 0),
            })
        })
        .filter(|model| !model.id.is_empty())
        .collect()
}

/// Model names out of a provider's list answer, sorted and without repeats.
pub fn listed(kind: &str, data: &Value) -> Vec<ModelInfo> {
    let rows = if kind == "ollama" {
        data["models"].as_array()
    } else {
        data["data"]
            .as_array()
            .or_else(|| data["models"].as_array())
    };
    let mut models: Vec<ModelInfo> = rows
        .into_iter()
        .flatten()
        .filter_map(|item| {
            if kind == "google" {
                let methods = item["supportedGenerationMethods"].as_array()?;
                if !methods
                    .iter()
                    .any(|method| method.as_str() == Some("generateContent"))
                {
                    return None;
                }
            }
            item["id"]
                .as_str()
                .or_else(|| item["name"].as_str())
                .map(|name| ModelInfo {
                    id: name.trim_start_matches("models/").to_owned(),
                    context: context_size(item),
                })
        })
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
}

fn ask(kind: &str, url: &str, key: Option<&str>) -> Vec<ModelInfo> {
    if ai::safe(url, key.is_some()).is_err() {
        return Vec::new();
    }
    let path = if kind == "ollama" {
        "api/tags"
    } else {
        "models"
    };
    let endpoint = format!("{}/{path}", url.trim().trim_end_matches('/'));
    let mut call = ureq::get(&endpoint).timeout(std::time::Duration::from_secs(12));
    if let Some(key) = key {
        call = match kind {
            "anthropic" => call
                .set("x-api-key", key)
                .set("anthropic-version", "2023-06-01"),
            "google" => call.set("x-goog-api-key", key),
            _ => call.set("authorization", &format!("Bearer {key}")),
        };
    }
    call.call()
        .ok()
        .and_then(|response| response.into_json::<Value>().ok())
        .map(|data| listed(kind, &data))
        .unwrap_or_default()
}

fn same_endpoint(first: &str, second: &str) -> bool {
    first.trim().trim_end_matches('/') == second.trim().trim_end_matches('/')
}

/// The key that goes with the form: the one being typed, or the stored one when the form
/// still names the saved provider.
fn key_for(s: &App, pair: &Pair) -> Option<String> {
    let typed = s.set.ai.key.text.trim();
    if !typed.is_empty() {
        return Some(typed.to_owned());
    }
    let saved = s.store.setting("provider.kind").as_deref() == Some(pair.0.as_str())
        && same_endpoint(
            &s.store.setting("provider.url").unwrap_or_default(),
            &pair.1,
        );
    saved
        .then(|| ai::custom_key_for(&pair.1).ok().flatten())
        .flatten()
}

/// Follows the Other provider form while it shows; an answer for a form that moved on is dropped.
pub fn tick_models(s: &mut App, tx: &mut Tx) -> bool {
    let found = FOUND.lock().ok().and_then(|mut found| found.take());
    let mut changed = false;
    if let Some((pair, list)) = found {
        if matches!(&s.set.ai.found, Models::Asking(asked) if *asked == pair) {
            if !list.is_empty() {
                persist(s, &pair, &list);
            }
            s.set.ai.found = Models::Found(pair, list);
            changed = true;
        }
    }
    if !(s.page == crate::Page::Settings && s.set.section == 5) {
        return changed;
    }
    let form = &s.set.ai;
    let now: Pair = (form.kind.clone(), form.url.text.trim().to_owned());
    if now.1.is_empty() {
        changed |= !matches!(form.found, Models::Idle);
        s.set.ai.found = Models::Idle;
        return changed;
    }
    if form.found.pair() != Some(&now) {
        let had = matches!(form.found, Models::Found(_, ref list) if !list.is_empty());
        let due = tx.clock() + 0.5;
        s.set.ai.found = Models::Due(now, due);
        tx.wake_at(due);
        return changed || had;
    }
    if let Models::Due(pair, at) = &form.found {
        if tx.clock() < *at {
            tx.wake_at(*at);
            return changed;
        }
        let pair = pair.clone();
        let key = key_for(s, &pair);
        s.set.ai.found = Models::Asking(pair.clone());
        let work = move || {
            let list = ask(&pair.0, &pair.1, key.as_deref());
            if let Ok(mut found) = FOUND.lock() {
                *found = Some((pair, list));
            }
            super::focus::wake_windows();
        };
        if std::thread::Builder::new()
            .name("ai-models".into())
            .spawn(work)
            .is_err()
        {
            s.set.ai.found = Models::Idle;
        }
    }
    changed
}

/// The found models as chips under the Model field; picking one fills the field.
pub(super) fn choices(s: &App, k: &Kit) -> Option<El> {
    let Models::Found(_, list) = &s.set.ai.found else {
        return None;
    };
    if list.is_empty() {
        return None;
    }
    let current = s.set.ai.model.text.trim();
    let mut chips = row().w_full().gap(5.0).pt(8.0).pb(8.0).flex_wrap();
    for info in list.iter().take(SHOWN) {
        let name = info.id.clone();
        let context = info.context;
        chips = chips.child(
            chip(&info.id, current == info.id, k)
                .key(format!("ai-model-{}", info.id))
                .on_press(move |s: &mut App| {
                    s.set.ai.model = rune::TextEdit::new(&name);
                    s.set.ai.context_size = context;
                    super::settings_ai::dirty_custom(s);
                }),
        );
    }
    Some(chips)
}

#[cfg(test)]
#[path = "settings_models_tests.rs"]
mod tests;
