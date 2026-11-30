//! Sambungan AI untuk Assistant.
//!
//! Dua jalur per penyedia:
//! - langganan: menjalankan program resmi penyedia yang sudah terpasang dan
//!   login di komputer (Codex CLI, Claude Code). Vestra tidak pernah melihat
//!   kredensial langganannya.
//! - API key: disimpan di penyimpanan kredensial OS (Windows Credential
//!   Manager), tidak di SQLite dan tidak dikirim balik ke renderer.

use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const SERVICE: &str = "Vestra AI";
const PROVIDERS: [&str; 3] = ["chatgpt", "claude", "antigravity"];

#[derive(Serialize)]
pub struct AiConnection {
    pub id: String,
    /// Program resmi yang ditemukan di PATH; `None` bila belum terpasang.
    pub cli: Option<String>,
    /// Jalur langganan tersedia untuk penyedia ini.
    pub subscription: bool,
    pub has_key: bool,
}

fn known(provider: &str) -> Result<(), String> {
    if PROVIDERS.contains(&provider) {
        Ok(())
    } else {
        Err("Unknown AI provider".to_string())
    }
}

fn cli_name(provider: &str) -> Option<&'static str> {
    match provider {
        "chatgpt" => Some("codex"),
        "claude" => Some("claude"),
        _ => None,
    }
}

pub(crate) fn find_program(name: &str, path: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(path)
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |extension| dir.join(format!("{name}{extension}")))
        })
        .find(|candidate| candidate.is_file())
}

fn cli_path(provider: &str) -> Option<PathBuf> {
    let name = cli_name(provider)?;
    find_program(name, &std::env::var("PATH").unwrap_or_default())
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

#[tauri::command]
pub fn ai_connections() -> Vec<AiConnection> {
    PROVIDERS
        .iter()
        .map(|provider| AiConnection {
            id: provider.to_string(),
            cli: cli_path(provider).map(|path| path.display().to_string()),
            subscription: cli_name(provider).is_some(),
            has_key: matches!(read_key(provider), Ok(Some(_))),
        })
        .collect()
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

/// Menjalankan program resmi penyedia sekali jalan; prompt lewat stdin supaya
/// tidak ada batas panjang argumen atau masalah kutip di Windows.
fn run_cli(provider: &str, model: &str, prompt: &str) -> Result<String, String> {
    let program = cli_path(provider).ok_or("The provider's app is not installed")?;
    let mut command = Command::new(&program);
    match provider {
        "chatgpt" => {
            command.args(["exec", "--skip-git-repo-check", "--sandbox", "read-only"]);
            if !model.is_empty() {
                command.args(["--model", model]);
            }
            command.arg("-");
        }
        _ => {
            // Hanya menjawab dari teks yang dikirim: tanpa alat baca file,
            // shell, atau web, supaya isi note tidak bisa memerintahnya
            // membuka file lain di komputer.
            command.args([
                "-p",
                "--output-format",
                "text",
                "--disallowedTools",
                "Bash,Read,Edit,Write,Glob,Grep,WebFetch,WebSearch,Task,NotebookEdit",
            ]);
            if !model.is_empty() {
                command.args(["--model", model]);
            }
        }
    }
    // Folder kosong: program tidak punya file pengguna untuk dibaca/diubah.
    let scratch = std::env::temp_dir().join("vestra-ai");
    std::fs::create_dir_all(&scratch).map_err(|error| error.to_string())?;
    // Jalur langganan tidak boleh diam-diam memakai (dan menagih) API key
    // yang kebetulan ada di lingkungan.
    for name in [
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
    ] {
        command.env_remove(name);
    }
    command
        .current_dir(&scratch)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() && !text.is_empty() {
        return Ok(text);
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = detail.trim();
    let tail: String = detail
        .chars()
        .rev()
        .take(400)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Err(if tail.is_empty() {
        "The provider's app returned no answer. Check that you are signed in.".to_string()
    } else {
        tail
    })
}

fn api_text(provider: &str, data: &serde_json::Value) -> String {
    let parts = match provider {
        "claude" => data["content"].as_array(),
        "antigravity" => data["candidates"][0]["content"]["parts"].as_array(),
        _ => return data["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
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
) -> Result<String, String> {
    let key = read_key(provider)?.ok_or("No API key saved for this provider")?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())?;
    let request = match provider {
        "claude" => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&serde_json::json!({
                "model": model,
                "max_tokens": 4096,
                "system": system,
                "messages": [{ "role": "user", "content": prompt }],
            })),
        "antigravity" => client
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ))
            .header("x-goog-api-key", &key)
            .json(&serde_json::json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            })),
        _ => client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(&key)
            .json(&serde_json::json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": prompt },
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
    Ok(text)
}

#[tauri::command]
pub async fn ai_ask(
    provider: String,
    via: String,
    model: String,
    system: String,
    prompt: String,
) -> Result<String, String> {
    known(&provider)?;
    // Gemini menampilkan nama model sebagai "models/<nama>".
    let model = model.trim().trim_start_matches("models/").to_string();
    if !model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c))
    {
        return Err("Model name has unsupported characters".to_string());
    }
    if via == "subscription" {
        if cli_name(&provider).is_none() {
            return Err("Subscription sign-in is not available for this provider".to_string());
        }
        let full = format!("{system}\n\n{prompt}");
        return tauri::async_runtime::spawn_blocking(move || run_cli(&provider, &model, &full))
            .await
            .map_err(|error| error.to_string())?;
    }
    if model.is_empty() {
        return Err("Choose a model first".to_string());
    }
    run_api(&provider, &model, &system, &prompt).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_program_on_the_given_path_only() {
        let dir = std::env::temp_dir().join(format!("vestra-ai-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = if cfg!(windows) { "codex.cmd" } else { "codex" };
        std::fs::write(dir.join(name), "").unwrap();
        let path = dir.display().to_string();
        assert_eq!(find_program("codex", &path), Some(dir.join(name)));
        assert_eq!(find_program("claude", &path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
    fn rejects_unknown_providers() {
        assert!(known("claude").is_ok());
        assert!(known("other").is_err());
    }
}
