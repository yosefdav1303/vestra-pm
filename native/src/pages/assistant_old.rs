//! Chats the Tauri app saved in the workspace, read once so they carry over.

use std::path::Path;

use serde_json::{Value, json};

/// The Tauri app's chat history in `root` in this app's shape, when there is one.
pub fn read(root: &Path) -> Option<Value> {
    let path = root.join(".vestra").join("assistant-history.json");
    [
        path.clone(),
        path.with_extension("json.tmp"),
        path.with_extension("json.bak"),
    ]
    .iter()
    .filter_map(|path| std::fs::read_to_string(path).ok())
    .find_map(|text| convert(&text))
}

pub fn convert(text: &str) -> Option<Value> {
    let old: Value = serde_json::from_str(text).ok()?;
    let chats = old["chats"].as_array()?;
    let archived = old["archived"].as_array()?;
    Some(json!({
        "folders": old["folders"].as_array().cloned().unwrap_or_default(),
        "chats": chats.iter().map(chat).collect::<Vec<_>>(),
        "archived": archived.iter().map(chat).collect::<Vec<_>>(),
    }))
}

fn chat(old: &Value) -> Value {
    let turns: Vec<Value> = old["messages"]
        .as_array()
        .map(|messages| {
            messages
                .iter()
                .map(|message| {
                    json!([
                        message["role"] == "user",
                        message["text"].as_str().unwrap_or("")
                    ])
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "id": old["id"].as_i64().unwrap_or_default(),
        "title": old["title"].as_str().unwrap_or_default(),
        "folder": old["folder"].as_str().unwrap_or_default(),
        "turns": turns,
        "acts": [],
    })
}

#[cfg(test)]
#[path = "assistant_old_tests.rs"]
mod tests;
