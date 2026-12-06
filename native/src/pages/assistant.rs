//! Assistant: one question to the provider whose API key Vestra already holds, answered as
//! text or as a screen drawn on a new canvas in the chosen design preset.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use rune::{El, TextEdit, Tx, row};
use rune_kit::{Button, ButtonVariant, Kit, Markdown, SelectOption, TextArea, TextInput};
use vestra_core::{
    CanvasPlacement, DESIGN_PRESETS, design_preset, design_prompt, encode_canvas_ui,
    parse_ui_design,
};

use super::{PRESET_SETTING, show_canvas};
use crate::i18n::t;
use crate::ui;
use crate::{App, Page, select};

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
    pub answer: String,
    pub error: Option<String>,
    /// The request in flight, and whether its answer is a screen to draw.
    waiting: Option<(Receiver<Result<String, String>>, bool)>,
}

impl Default for Chat {
    fn default() -> Self {
        Chat {
            provider: "chatgpt".into(),
            prompt: TextEdit::new(""),
            key: TextEdit::new(""),
            answer: String::new(),
            error: None,
            waiting: None,
        }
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

fn ask(s: &mut App, design: bool) {
    let prompt = s.chat.prompt.text.trim().to_owned();
    if prompt.is_empty() || s.chat.busy() {
        return;
    }
    let provider = s.chat.provider.clone();
    let key = match stored_key(&provider) {
        Ok(Some(key)) => key,
        Ok(None) => return s.chat.error = Some(t("No API key saved for this provider yet").into()),
        Err(error) => return s.chat.error = Some(error),
    };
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
            Ok(()) => s.chat.answer = String::new(),
            Err(error) => s.chat.error = Some(error),
        },
        Ok(text) => s.chat.answer = text,
        Err(error) => s.chat.error = Some(error),
    }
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

pub fn assistant(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let providers = PROVIDERS
        .iter()
        .map(|(id, name, _)| SelectOption::new(*id, *name))
        .collect();
    let presets = DESIGN_PRESETS
        .iter()
        .map(|preset| SelectOption::new(preset.id, preset.name))
        .collect();
    let busy = s.chat.busy();
    let top = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(ui::label(t("Provider"), k))
        .child(
            select(
                s,
                "provider",
                providers,
                Some(&s.chat.provider),
                |s, value| s.chat.provider = value.to_owned(),
            )
            .build(k, layer),
        )
        .child(el_grow())
        .child(ui::label(t("Design preset"), k))
        .child(
            select(s, "chat-preset", presets, Some(&s.preset), |s, value| {
                s.preset = value.to_owned();
                s.store.write(|connection| {
                    vestra_core::write_setting(connection, PRESET_SETTING, value)
                });
            })
            .build(k, layer),
        );
    let prompt = TextArea::new(&s.chat.prompt)
        .width(None)
        .auto_grow(4, 240)
        .placeholder(t("Ask something, or describe a screen to design"))
        .on_edit(|s: &mut App| &mut s.chat.prompt)
        .build(k);
    let actions = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            Button::new(t("Ask"))
                .disabled(busy)
                .on_press(|s: &mut App| ask(s, false))
                .build(k)
                .key("ask"),
        )
        .child(
            Button::new(t("Design on Canvas"))
                .variant(ButtonVariant::Outline)
                .disabled(busy)
                .on_press(|s: &mut App| ask(s, true))
                .build(k)
                .key("design"),
        )
        .child(ui::muted(
            if busy {
                t("Waiting for the answer…")
            } else {
                ""
            },
            k,
        ));
    let key = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row().grow(1.0).child(
                TextInput::new(&s.chat.key)
                    .secure()
                    .placeholder(t("API key for this provider (kept in the system keychain)"))
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.chat.key)
                    .on_submit(save_key)
                    .build(k),
            ),
        )
        .child(
            Button::new(t("Save key"))
                .variant(ButtonVariant::Outline)
                .on_press_tx(save_key)
                .build(k)
                .key("save-key"),
        );
    let mut body = body.child(top).child(prompt).child(actions);
    if let Some(error) = &s.chat.error {
        body = body.child(
            rune::text(error.clone())
                .font(k.ty.ui)
                .color(k.c.danger.fg)
                .wrap(),
        );
    }
    if !s.chat.answer.is_empty() {
        body = body.child(
            ui::card(k)
                .w_full()
                .padding(16.0)
                .child(Markdown::new(s.chat.answer.clone()).build(k)),
        );
    }
    body.child(key)
}

fn el_grow() -> El {
    rune::el().grow(1.0)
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
