//! The models a provider offers: for a stored API key, and for the address typed under Other
//! provider, read a moment after the form settles.

use std::sync::Mutex;
use std::time::Instant;

use rune::{El, Tx, row};
use rune_kit::Kit;
use serde_json::Value;

use super::ai::{self, MAKERS};
use super::settings::chip;
use crate::App;

const SHOWN: usize = 14;

/// Provider kind and base URL the models belong to.
type Pair = (String, String);

/// A model id, its name for people and, when the provider says it, its context window in tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub context: Option<u64>,
}

/// Why a provider did not list its models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoList {
    /// The provider refused the key.
    Key,
    Unreached,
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
            serde_json::json!({"id": model.id, "name": model.name, "context": model.context})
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
            let id = item["id"].as_str()?;
            Some(ModelInfo {
                id: id.to_owned(),
                name: item["name"].as_str().unwrap_or(id).to_owned(),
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
                .map(|name| {
                    let id = name.trim_start_matches("models/");
                    let shown = ["display_name", "displayName"]
                        .iter()
                        .find_map(|key| item[*key].as_str());
                    ModelInfo {
                        id: id.to_owned(),
                        name: shown.unwrap_or(id).to_owned(),
                        context: context_size(item),
                    }
                })
        })
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
}

/// Speech, picture and search models, and the ones that do not answer over the chat address.
const NOT_FOR_CHAT: [&str; 22] = [
    "audio",
    "realtime",
    "transcribe",
    "tts",
    "image",
    "embedding",
    "moderation",
    "instruct",
    "search",
    "live",
    "aqa",
    "robotics",
    "computer-use",
    "veo",
    "sora",
    "dall-e",
    "whisper",
    "babbage",
    "davinci",
    "codex",
    "-pro",
    "deep-research",
];

/// The version numbers in a model's id. Dates and window sizes are no version.
fn version(id: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    let mut digits = String::new();
    for c in id.chars().chain(['.']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if let Some(number) = digits
            .parse()
            .ok()
            .filter(|number| *number < 100 && c != 'k')
        {
            numbers.push(number);
        }
        digits.clear();
    }
    numbers
}

/// The same model under a dated id, next to the id that always means its latest release.
fn dated(id: &str, list: &[ModelInfo]) -> bool {
    list.iter().any(|other| {
        id.strip_prefix(other.id.as_str())
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|rest| {
                rest.len() > 2 && rest.chars().all(|c| c.is_ascii_digit() || c == '-')
            })
    })
}

/// The models of a provider's own list that answer in a chat, newest first.
pub(super) fn for_chat<'a>(kind: &str, list: &'a [ModelInfo]) -> Vec<&'a ModelInfo> {
    let ours = |id: &str| {
        let mut letters = id.chars();
        kind != "openai"
            || id.starts_with("gpt-")
            || letters.next() == Some('o') && letters.next().is_some_and(|c| c.is_ascii_digit())
    };
    // Google's and Anthropic's strongest models are called Pro and do answer in a chat.
    let other = |id: &str| {
        NOT_FOR_CHAT
            .iter()
            .any(|word| id.contains(word) && (kind == "openai" || *word != "-pro"))
    };
    let mut found: Vec<_> = list
        .iter()
        .filter(|model| ours(&model.id) && !other(&model.id) && !dated(&model.id, list))
        .collect();
    found.sort_by_cached_key(|model| std::cmp::Reverse(version(&model.id)));
    found
}

/// The model a new key starts with: the newest one of the provider's middle price class.
pub(super) fn starting(kind: &str, list: &[ModelInfo]) -> Option<String> {
    let class = match kind {
        "anthropic" => "sonnet",
        "google" => "flash",
        _ => "mini",
    };
    let offered = for_chat(kind, list);
    let plain = |model: &&&ModelInfo| {
        model.id.contains(class) && !model.id.contains("lite") && !model.id.contains("preview")
    };
    offered
        .iter()
        .find(plain)
        .or(offered.first())
        .map(|model| model.id.clone())
}

fn ask(kind: &str, url: &str, key: Option<&str>) -> Vec<ModelInfo> {
    read_list(kind, url, key).unwrap_or_default()
}

fn read_list(kind: &str, url: &str, key: Option<&str>) -> Result<Vec<ModelInfo>, NoList> {
    if ai::safe(url, key.is_some()).is_err() {
        return Err(NoList::Unreached);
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
    match call.call() {
        Ok(response) => response
            .into_json::<Value>()
            .map(|data| listed(kind, &data))
            .map_err(|_| NoList::Unreached),
        // Google answers 400 to a key it does not know.
        Err(ureq::Error::Status(401 | 403, _)) => Err(NoList::Key),
        Err(ureq::Error::Status(400, _)) if kind == "google" => Err(NoList::Key),
        Err(_) => Err(NoList::Unreached),
    }
}

/// What a provider offers for the API key stored on its card.
#[derive(Default)]
pub struct Offer {
    pub list: Vec<ModelInfo>,
    read: Option<Instant>,
    asking: bool,
}

static OFFERS: Mutex<Vec<(usize, Result<Vec<ModelInfo>, NoList>)>> = Mutex::new(Vec::new());

/// Reads the models a stored key can use.
pub(super) fn read_offer(s: &mut App, index: usize) {
    let offer = &mut s.set.ai.offers[index];
    if offer.asking {
        return;
    }
    offer.asking = true;
    offer.read = Some(Instant::now());
    let work = move || {
        let maker = &MAKERS[index];
        let found = match ai::key(maker.id) {
            Ok(Some(key)) => read_list(maker.kind, ai::kind_base(maker.kind), Some(&key)),
            _ => Err(NoList::Unreached),
        };
        if let Ok(mut offers) = OFFERS.lock() {
            offers.push((index, found));
        }
        super::focus::wake_windows();
    };
    if std::thread::Builder::new()
        .name("ai-models".into())
        .spawn(work)
        .is_err()
    {
        s.set.ai.offers[index].asking = false;
    }
}

/// Lands what the providers offer, and reads it again once it is an hour old.
fn tick_offers(s: &mut App) -> bool {
    let landed = OFFERS
        .lock()
        .map(|mut offers| std::mem::take(&mut *offers))
        .unwrap_or_default();
    let mut changed = !landed.is_empty();
    for (index, found) in landed {
        s.set.ai.offers[index].asking = false;
        super::settings_ai::offered(s, index, found);
    }
    if super::settings_sub::shown(s) {
        for index in 0..MAKERS.len() {
            let old = |at: Instant| at.elapsed() > super::settings_sub::FRESH;
            let offer = &s.set.ai.offers[index];
            if s.set.ai.holds_key(index) && !offer.asking && offer.read.is_none_or(old) {
                read_offer(s, index);
                changed = true;
            }
        }
    }
    changed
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
    let mut changed = tick_offers(s);
    if let Some((pair, list)) = found {
        if matches!(&s.set.ai.found, Models::Asking(asked) if *asked == pair) {
            if !list.is_empty() {
                persist(s, &pair, &list);
            }
            s.set.ai.found = Models::Found(pair, list);
            changed = true;
        }
    }
    if !(s.page == crate::Page::Settings && s.set.section == super::settings::AI) {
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
