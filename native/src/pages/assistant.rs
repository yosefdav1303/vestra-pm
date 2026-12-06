//! Assistant: one question to the provider whose API key Vestra already holds, answered as
//! text or as a screen drawn on a new canvas in the chosen design preset.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use rune::{TextEdit, Tx};
use vestra_core::{
    CanvasPlacement, design_preset, design_prompt, encode_canvas_ui, parse_ui_design,
};

use super::show_canvas;
use crate::i18n::t;
use crate::{App, Page};

/// The keyring service the Tauri app stores provider keys under.
const SERVICE: &str = "Vestra AI";
pub(super) const PROVIDERS: [(&str, &str, &str); 3] = [
    ("chatgpt", "ChatGPT", "gpt-4o-mini"),
    ("claude", "Claude", "claude-sonnet-4-5"),
    ("antigravity", "Gemini", "gemini-2.5-flash"),
];
const CHAT_PROMPT: &str = "You are the assistant inside Vestra, a local-first notes and tasks app. Answer briefly, in Markdown, in the user's language.";

pub struct Chat {
    pub provider: String,
    pub prompt: TextEdit,
    pub key: TextEdit,
    pub error: Option<String>,
    /// The open conversation: who spoke (true for the user) and what was said.
    pub thread: Vec<(bool, String)>,
    /// Saved conversations, newest first: id, title, folder, turns.
    pub chats: Vec<SavedChat>,
    /// Archived conversations, kept as saved so they can be restored.
    pub archived: Vec<serde_json::Value>,
    pub current: Option<i64>,
    pub folder: TextEdit,
    pub folders: Vec<String>,
    pub wide: bool,
    /// The request in flight, and whether its answer is a screen to draw.
    waiting: Option<(Receiver<Result<String, String>>, bool)>,
}

impl Default for Chat {
    fn default() -> Self {
        Chat {
            provider: "chatgpt".into(),
            prompt: TextEdit::new(""),
            key: TextEdit::new(""),
            error: None,
            thread: Vec::new(),
            chats: Vec::new(),
            archived: Vec::new(),
            current: None,
            folder: TextEdit::new(""),
            folders: Vec::new(),
            wide: false,
            waiting: None,
        }
    }
}

pub struct SavedChat {
    pub id: i64,
    pub title: String,
    pub folder: String,
    pub turns: Vec<(bool, String)>,
}

const CHATS: &str = "native.chats";

pub fn load_chats(s: &mut App) {
    let saved: serde_json::Value = s
        .store
        .setting(CHATS)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    s.chat.folders = saved["folders"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    s.chat.archived = saved["archived"].as_array().cloned().unwrap_or_default();
    s.chat.chats = saved["chats"]
        .as_array()
        .map(|chats| {
            chats
                .iter()
                .map(|chat| SavedChat {
                    id: chat["id"].as_i64().unwrap_or_default(),
                    title: chat["title"].as_str().unwrap_or_default().to_owned(),
                    folder: chat["folder"].as_str().unwrap_or_default().to_owned(),
                    turns: chat["turns"]
                        .as_array()
                        .map(|turns| {
                            turns
                                .iter()
                                .map(|turn| {
                                    (
                                        turn[0].as_bool().unwrap_or_default(),
                                        turn[1].as_str().unwrap_or_default().to_owned(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
}

/// Writes the open conversation back into the saved list and stores the list.
pub(super) fn save_chats(s: &mut App) {
    if !s.chat.thread.is_empty() {
        let id = s
            .chat
            .current
            .unwrap_or_else(|| s.chat.chats.iter().map(|chat| chat.id).max().unwrap_or(0) + 1);
        s.chat.current = Some(id);
        let turns = s.chat.thread.clone();
        match s.chat.chats.iter_mut().find(|chat| chat.id == id) {
            Some(chat) => chat.turns = turns,
            None => {
                let title: String = turns[0]
                    .1
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(60)
                    .collect();
                s.chat.chats.insert(
                    0,
                    SavedChat {
                        id,
                        title,
                        folder: String::new(),
                        turns,
                    },
                );
            }
        }
    }
    let chats: Vec<serde_json::Value> = s
        .chat
        .chats
        .iter()
        .map(|chat| {
            serde_json::json!({ "id": chat.id, "title": chat.title, "folder": chat.folder, "turns": chat.turns })
        })
        .collect();
    let raw = serde_json::json!({ "folders": s.chat.folders, "chats": chats, "archived": s.chat.archived })
        .to_string();
    s.store
        .write(|connection| vestra_core::write_setting(connection, CHATS, &raw));
}

/// What the workspace itself can say without a provider: the notes and tasks that mention the words.
fn local_answer(s: &App, prompt: &str) -> String {
    let words: Vec<String> = prompt
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() > 3)
        .map(str::to_owned)
        .collect();
    let hit = |text: &str| {
        let text = text.to_lowercase();
        words.iter().any(|word| text.contains(word))
    };
    let mut lines = Vec::new();
    for note in s
        .store
        .notes
        .iter()
        .filter(|note| note.deleted_at.is_none() && (hit(&note.title) || hit(&note.body)))
        .take(5)
    {
        lines.push(format!("- **{}** ({})", note.title, t("Pages")));
    }
    for task in s
        .store
        .tasks
        .iter()
        .filter(|task| task.deleted_at.is_none() && (hit(&task.title) || hit(&task.description)))
        .take(5)
    {
        lines.push(format!(
            "- **{}** ({})",
            task.title,
            t(crate::ui::status_label(&task.status))
        ));
    }
    if lines.is_empty() {
        t("Nothing in local notes or tasks matches that. Set up a provider in Settings for full answers.").to_owned()
    } else {
        format!("{}\n\n{}", t("From your workspace:"), lines.join("\n"))
    }
}

impl Chat {
    pub fn busy(&self) -> bool {
        self.waiting.is_some()
    }
}

fn stored_key(provider: &str) -> Result<Option<String>, String> {
    match keyring::Entry::new(SERVICE, provider).and_then(|entry| entry.get_password()) {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// The request body and where it goes, per provider (the shapes `src-tauri/src/ai.rs` sends).
fn request(provider: &str, model: &str, system: &str, prompt: &str) -> (String, serde_json::Value) {
    match provider {
        "claude" => (
            "https://api.anthropic.com/v1/messages".into(),
            serde_json::json!({ "model": model, "max_tokens": 4096, "system": system, "messages": [{ "role": "user", "content": prompt }] }),
        ),
        "antigravity" => (
            format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ),
            serde_json::json!({ "systemInstruction": { "parts": [{ "text": system }] }, "contents": [{ "role": "user", "parts": [{ "text": prompt }] }] }),
        ),
        _ => (
            "https://api.openai.com/v1/chat/completions".into(),
            serde_json::json!({ "model": model, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": prompt }] }),
        ),
    }
}

fn answer_text(provider: &str, data: &serde_json::Value) -> String {
    let parts = match provider {
        "claude" => data["content"].as_array(),
        "antigravity" => data["candidates"][0]["content"]["parts"].as_array(),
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

fn send(
    provider: &str,
    key: &str,
    model: &str,
    system: &str,
    prompt: &str,
) -> Result<String, String> {
    let (url, body) = request(provider, model, system, prompt);
    let call = ureq::post(&url).timeout(std::time::Duration::from_secs(120));
    let call = match provider {
        "claude" => call
            .set("x-api-key", key)
            .set("anthropic-version", "2023-06-01"),
        "antigravity" => call.set("x-goog-api-key", key),
        _ => call.set("authorization", &format!("Bearer {key}")),
    };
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
    Some(answer_text(provider, &data))
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "Provider returned no text.".to_owned())
}

pub(super) fn has_key(s: &App) -> bool {
    matches!(stored_key(&s.chat.provider), Ok(Some(_)))
}

pub(super) fn ask(s: &mut App, design: bool) {
    let prompt = s.chat.prompt.text.trim().to_owned();
    if prompt.is_empty() || s.chat.busy() {
        return;
    }
    let provider = s.chat.provider.clone();
    let key = match stored_key(&provider) {
        Ok(Some(key)) => key,
        Ok(None) if design => {
            return s.chat.error = Some(t("No API key saved for this provider yet").into());
        }
        Ok(None) => {
            let answer = local_answer(s, &prompt);
            s.chat.thread.push((true, prompt));
            s.chat.thread.push((false, answer));
            (s.chat.prompt, s.chat.error) = (TextEdit::new(""), None);
            return save_chats(s);
        }
        Err(error) => return s.chat.error = Some(error),
    };
    s.chat.thread.push((true, prompt.clone()));
    s.chat.prompt = TextEdit::new("");
    let model = PROVIDERS
        .iter()
        .find(|(id, _, _)| *id == provider)
        .map_or("gpt-4o-mini", |(_, _, model)| *model);
    let system = if design {
        design_prompt(design_preset(&s.preset))
    } else {
        CHAT_PROMPT.to_owned()
    };
    let (reply, inbox) = channel();
    let work = move || {
        reply
            .send(send(&provider, &key, model, &system, &prompt))
            .ok();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("assistant".into())
        .spawn(work)
    {
        return s.chat.error = Some(error.to_string());
    }
    (s.chat.error, s.chat.waiting) = (None, Some((inbox, design)));
}

/// Draws a designed screen on a canvas of its own and opens it.
fn draw(s: &mut App, answer: &str) -> Result<(), String> {
    let design = parse_ui_design(answer, t("Design"))
        .ok_or_else(|| t("The answer was not a screen that can be drawn").to_owned())?;
    let name: String = design.title.chars().take(80).collect();
    let made = s.store.write(|connection| {
        let canvas = vestra_core::create_canvas(connection, &name)?;
        for element in &design.elements {
            let placement = CanvasPlacement {
                x: element.x,
                y: element.y,
                w: element.w,
                h: element.h,
                text: encode_canvas_ui(element),
                color: element.color.clone(),
            };
            vestra_core::create_canvas_item(
                connection,
                canvas.id,
                "component".into(),
                placement,
                None,
                None,
            )?;
        }
        Ok(canvas.id)
    });
    let id = made.ok_or_else(|| s.store.error.clone().unwrap_or_default())?;
    show_canvas(s, id);
    s.page = Page::Canvas;
    Ok(())
}

/// Takes the answer once it has arrived. True when something on screen changed.
pub fn poll_chat(s: &mut App, tx: &mut Tx) -> bool {
    let Some((inbox, design)) = &s.chat.waiting else {
        return false;
    };
    let design = *design;
    let reply = match inbox.try_recv() {
        Ok(reply) => reply,
        Err(TryRecvError::Empty) => {
            tx.wake_after(std::time::Duration::from_millis(150));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err("The request stopped before it answered".to_owned()),
    };
    s.chat.waiting = None;
    match reply {
        Ok(text) if design => match draw(s, &text) {
            Ok(()) => s
                .chat
                .thread
                .push((false, t("Drawn on a new canvas.").to_owned())),
            Err(error) => s.chat.error = Some(error),
        },
        Ok(text) => s.chat.thread.push((false, text)),
        Err(error) => s.chat.error = Some(error),
    }
    save_chats(s);
    true
}

pub(super) fn save_key(s: &mut App, _: &mut Tx) {
    let key = s.chat.key.text.trim().to_owned();
    if key.is_empty() {
        return;
    }
    match keyring::Entry::new(SERVICE, &s.chat.provider).and_then(|entry| entry.set_password(&key))
    {
        Ok(()) => (s.chat.key, s.chat.error) = (TextEdit::new(""), None),
        Err(error) => s.chat.error = Some(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_provider_gets_its_own_request_and_answer_shape() {
        let (url, body) = request("claude", "m", "sys", "hi");
        assert!(
            url.contains("anthropic")
                && body["system"] == "sys"
                && body["messages"][0]["content"] == "hi"
        );
        let (url, body) = request("antigravity", "m", "sys", "hi");
        assert!(
            url.ends_with("/models/m:generateContent")
                && body["contents"][0]["parts"][0]["text"] == "hi"
        );
        let (url, body) = request("chatgpt", "m", "sys", "hi");
        assert!(url.contains("openai") && body["messages"][1]["content"] == "hi");
        assert_eq!(
            answer_text(
                "claude",
                &serde_json::json!({ "content": [{ "text": "a" }, { "text": "b" }] })
            ),
            "a\nb"
        );
        assert_eq!(
            answer_text(
                "antigravity",
                &serde_json::json!({ "candidates": [{ "content": { "parts": [{ "text": "g" }] } }] })
            ),
            "g"
        );
        assert_eq!(
            answer_text(
                "chatgpt",
                &serde_json::json!({ "choices": [{ "message": { "content": "o" } }] })
            ),
            "o"
        );
    }
}
