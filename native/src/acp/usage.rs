//! Batas langganan tiap penyedia: persen terpakai dan waktu reset. Dibaca dari
//! program resmi penyedia dengan login miliknya sendiri; Vestra tidak pernah
//! melihat token login.
//! - ChatGPT: `codex app-server`, `account/rateLimits/read`.
//! - Claude: Claude Agent SDK yang ikut terpasang bersama agen ACP.
//! - Antigravity: perintah `/usage` agen ACP.

use super::{self as ai_acp, Agent, Client};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct AiUsageWindow {
    pub label: String,
    /// 0–100, bagian yang sudah terpakai.
    pub percent: f64,
    /// Detik epoch (ChatGPT) atau waktu ISO; kosong bila tidak dilaporkan.
    pub resets_at: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct AiUsage {
    /// "ok", "signed_out", "unavailable", atau "error".
    pub status: String,
    pub plan: Option<String>,
    pub windows: Vec<AiUsageWindow>,
    pub message: Option<String>,
}

impl AiUsage {
    fn state(status: &str, message: &str) -> Self {
        Self {
            status: status.to_string(),
            message: (!message.is_empty()).then(|| message.to_string()),
            ..Self::default()
        }
    }
}

pub fn read(root: &Path, provider: &str) -> AiUsage {
    let gate = ai_acp::gate(root, provider);
    let _open = gate.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !ai_acp::installed(root, provider) {
        return AiUsage::state("unavailable", "Install this provider first");
    }
    match provider {
        "chatgpt" => codex(root),
        "claude" => claude(root),
        _ => antigravity(root),
    }
}

fn signed_out(message: &str) -> bool {
    let lower = message.to_lowercase();
    ["sign in", "not logged in", "login", "unauthorized", "auth"]
        .iter()
        .any(|word| lower.contains(word))
}

fn codex(root: &Path) -> AiUsage {
    let program = ai_acp::npm_bin(&root.join("chatgpt"), "codex");
    if !program.is_file() {
        return AiUsage::state("unavailable", "Codex usage is not available");
    }
    let agent = Agent {
        program,
        args: vec!["app-server"],
    };
    let Ok(mut client) = Client::start(&agent, root, "chatgpt") else {
        return AiUsage::state("error", "Codex could not start");
    };
    let wait = Duration::from_secs(20);
    let hello = client.request(
        "initialize",
        json!({
            "clientInfo": { "name": "vestra", "title": "Vestra", "version": "0.0.0" },
            "capabilities": { "experimentalApi": true },
        }),
        wait,
    );
    if hello.is_err()
        || client
            .send(&json!({ "jsonrpc": "2.0", "method": "initialized" }))
            .is_err()
    {
        return AiUsage::state("error", "Codex did not answer");
    }
    match client.request("account/rateLimits/read", json!({}), wait) {
        Ok(result) => codex_usage(&result),
        Err(message) if signed_out(&message) => AiUsage::state("signed_out", ""),
        Err(_) => AiUsage::state("error", "Codex could not read the plan limits"),
    }
}

fn has_window(snapshot: &Value) -> bool {
    !snapshot["primary"].is_null() || !snapshot["secondary"].is_null()
}

pub(crate) fn codex_usage(result: &Value) -> AiUsage {
    let direct = &result["rateLimits"];
    let snapshot = if has_window(direct) {
        Some(direct)
    } else {
        result["rateLimitsByLimitId"].as_object().and_then(|all| {
            all.get("codex")
                .filter(|value| has_window(value))
                .or_else(|| all.values().find(|value| has_window(value)))
        })
    };
    let Some(snapshot) = snapshot else {
        return AiUsage::state("unavailable", "Codex did not report plan limits");
    };
    let window = |value: &Value, fallback: &str, bucket: Option<&str>| {
        let percent = value["usedPercent"].as_f64()?.clamp(0.0, 100.0);
        // Nama mengikuti lama jendela yang dilaporkan, supaya dua jendela
        // berbeda tidak tampil dengan nama yang sama.
        let label = match value["windowDurationMins"].as_i64() {
            Some(300) => "5-hour limit".to_string(),
            Some(10080) => "Weekly limit".to_string(),
            Some(mins) if mins > 0 && mins % 1440 == 0 => format!("{}-day limit", mins / 1440),
            Some(mins) if mins >= 60 => format!("{}-hour limit", mins / 60),
            Some(mins) if mins > 0 => format!("{mins}-minute limit"),
            _ => fallback.to_string(),
        };
        let resets_at = match &value["resetsAt"] {
            Value::Number(seconds) => Some((seconds.as_f64()? as i64).to_string()),
            Value::String(text) => Some(text.clone()),
            _ => None,
        };
        Some(AiUsageWindow {
            label: match bucket {
                Some(bucket) => format!("{label} · {bucket}"),
                None => label,
            },
            percent,
            resets_at,
        })
    };
    let pair = |snapshot: &Value, bucket: Option<&str>| {
        [
            window(&snapshot["primary"], "5-hour limit", bucket),
            window(&snapshot["secondary"], "Weekly limit", bucket),
        ]
    };
    let mut windows: Vec<_> = pair(snapshot, None).into_iter().flatten().collect();
    // Batas tambahan per model (bucket selain yang utama) ikut ditampilkan.
    for (id, other) in result["rateLimitsByLimitId"]
        .as_object()
        .into_iter()
        .flatten()
    {
        if other == snapshot {
            continue;
        }
        let name = other["limitName"].as_str().unwrap_or(id);
        windows.extend(pair(other, Some(name)).into_iter().flatten());
    }
    if windows.is_empty() {
        return AiUsage::state("unavailable", "Codex did not report plan limits");
    }
    let plan = [&snapshot["planType"], &direct["planType"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|plan| !plan.is_empty() && !plan.eq_ignore_ascii_case("unknown"))
        .map(str::to_string);
    AiUsage {
        status: "ok".to_string(),
        plan,
        windows,
        message: None,
    }
}

/// Hanya meminta batas paket (`skipBehaviors`): tanpa file sesi, tanpa MCP,
/// tanpa setelan pengguna. Mencetak satu baris JSON; tidak pernah email akun.
const CLAUDE_SCRIPT: &str = r#"
import { pathToFileURL } from 'node:url'
const out = (value) => { process.stdout.write(JSON.stringify(value) + '\n'); process.exit(0) }
setTimeout(() => out({ error: 'Claude usage timed out' }), 25000).unref()
try {
  const { query } = await import(pathToFileURL(process.env.VESTRA_CLAUDE_SDK).href)
  const idle = (async function* () { await new Promise(() => {}) })()
  const q = query({ prompt: idle, options: { persistSession: false, mcpServers: {}, strictMcpConfig: true, settingSources: [] } })
  await q.initializationResult()
  const usage = await q.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET({ skipBehaviors: true })
  const limits = usage?.rate_limits
  out({
    subscription_type: usage?.subscription_type ?? null,
    rate_limits_available: usage?.rate_limits_available ?? null,
    rate_limits: limits ? {
      limits: limits.limits ?? null,
      five_hour: limits.five_hour ?? null,
      seven_day: limits.seven_day ?? null,
      seven_day_opus: limits.seven_day_opus ?? null,
      seven_day_sonnet: limits.seven_day_sonnet ?? null,
      model_scoped: limits.model_scoped ?? null
    } : null
  })
} catch (error) {
  out({ error: String(error?.message ?? error) })
}
"#;

fn claude(root: &Path) -> AiUsage {
    let sdk = root
        .join("claude")
        .join("node_modules")
        .join("@anthropic-ai")
        .join("claude-agent-sdk")
        .join("sdk.mjs");
    let Some(node) = ai_acp::on_path("node").filter(|_| sdk.is_file()) else {
        return AiUsage::state("unavailable", "Claude usage is not available");
    };
    let mut command = Command::new(node);
    command
        .args(["--input-type=module", "-e", CLAUDE_SCRIPT])
        .current_dir(std::env::temp_dir())
        .env("VESTRA_CLAUDE_SDK", sdk)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for name in ai_acp::API_KEY_ENV {
        command.env_remove(name);
    }
    ai_acp::quiet(&mut command);
    let Ok(mut child) = command.spawn() else {
        return AiUsage::state("error", "Could not start the Claude usage check");
    };
    ai_acp::adopt(&child);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(150));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return AiUsage::state("error", "Claude usage timed out");
            }
        }
    }
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut output);
    }
    claude_usage(&output)
}

pub(crate) fn claude_usage(output: &str) -> AiUsage {
    let Some(value) = output
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
    else {
        return AiUsage::state("error", "Claude usage could not be read");
    };
    if let Some(error) = value["error"].as_str() {
        let short: String = error.chars().take(160).collect();
        return AiUsage::state("error", &short);
    }
    let plan = value["subscription_type"].as_str().map(str::to_string);
    if value["rate_limits_available"] == false {
        // Tanpa jenis paket sama sekali berarti belum login.
        return AiUsage {
            status: if plan.is_none() {
                "signed_out"
            } else {
                "unavailable"
            }
            .to_string(),
            plan,
            ..AiUsage::default()
        };
    }
    let limits = &value["rate_limits"];
    let text = |value: &Value| value.as_str().map(str::to_string);
    let mut windows: Vec<AiUsageWindow> = limits["limits"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let scope = item["scope"]
                        .as_str()
                        .or_else(|| item["scope"]["name"].as_str());
                    let base = match item["group"].as_str().or(item["kind"].as_str())? {
                        "session" => "5-hour limit",
                        "weekly" | "weekly_all" | "weekly_scoped" => "Weekly limit",
                        other => other,
                    };
                    Some(AiUsageWindow {
                        label: match scope {
                            Some(scope) => format!("{base} · {scope}"),
                            None => base.to_string(),
                        },
                        percent: item["percent"].as_f64()?.clamp(0.0, 100.0),
                        resets_at: text(&item["resets_at"]),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if windows.is_empty() {
        // SDK lama: objek per jendela dengan `utilization` 0–100.
        windows = [
            ("five_hour", "5-hour limit"),
            ("seven_day", "Weekly limit"),
            ("seven_day_opus", "Weekly limit · Opus"),
            ("seven_day_sonnet", "Weekly limit · Sonnet"),
        ]
        .into_iter()
        .filter_map(|(key, label)| {
            Some(AiUsageWindow {
                label: label.to_string(),
                percent: limits[key]["utilization"].as_f64()?.clamp(0.0, 100.0),
                resets_at: text(&limits[key]["resets_at"]),
            })
        })
        .collect();
        // Batas mingguan per model yang dinamai server.
        for item in limits["model_scoped"].as_array().into_iter().flatten() {
            let (Some(name), Some(percent)) =
                (item["display_name"].as_str(), item["utilization"].as_f64())
            else {
                continue;
            };
            let label = format!("Weekly limit · {name}");
            if windows.iter().all(|window| window.label != label) {
                windows.push(AiUsageWindow {
                    label,
                    percent: percent.clamp(0.0, 100.0),
                    resets_at: text(&item["resets_at"]),
                });
            }
        }
    }
    AiUsage {
        status: if windows.is_empty() {
            "unavailable"
        } else {
            "ok"
        }
        .to_string(),
        plan,
        windows,
        message: None,
    }
}

fn antigravity(root: &Path) -> AiUsage {
    let Ok((mut client, cwd)) = ai_acp::open(root, "antigravity") else {
        return AiUsage::state("error", "Antigravity could not start");
    };
    if client.no_subscription() {
        return AiUsage::state("signed_out", "");
    }
    let session = match client.new_session(&cwd) {
        Ok(session) => session,
        Err(message) if signed_out(&message) => return AiUsage::state("signed_out", ""),
        Err(_) => return AiUsage::state("error", "Antigravity did not answer"),
    };
    let Some(id) = session["sessionId"].as_str().map(str::to_string) else {
        return AiUsage::state("error", "Antigravity did not answer");
    };
    // Tanpa perintah /usage, teks "/usage" akan jadi pertanyaan biasa yang
    // memakai kuota; jadi tunggu sampai agen mengumumkannya.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.commands.iter().any(|name| name == "usage") {
        if Instant::now() > deadline {
            return AiUsage::state(
                "unavailable",
                "This version of Antigravity has no /usage command",
            );
        }
        client.settle(Duration::from_millis(300));
    }
    client.answer.clear();
    let sent = client.request(
        "session/prompt",
        json!({ "sessionId": id, "prompt": [{ "type": "text", "text": "/usage" }] }),
        Duration::from_secs(60),
    );
    if sent.is_err() {
        return AiUsage::state("error", "Antigravity usage could not be read");
    }
    client.settle(Duration::from_millis(200));
    antigravity_usage(&client.answer)
}

/// "Dec 04, 2026, 16:00 UTC" menjadi waktu ISO.
fn reset_iso(text: &str) -> Option<String> {
    let text = text.trim().strip_suffix(" UTC")?;
    let mut parts = text.split(", ");
    let (month, day) = parts.next()?.split_once(' ')?;
    let year: u32 = parts.next()?.trim().parse().ok()?;
    let (hour, minute) = parts.next()?.trim().split_once(':')?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| *name == month)?
        + 1;
    let (day, hour, minute): (u32, u32, u32) =
        (day.parse().ok()?, hour.parse().ok()?, minute.parse().ok()?);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:00Z"
    ))
}

pub(crate) fn antigravity_usage(text: &str) -> AiUsage {
    let mut lines = text.lines();
    if !lines.any(|line| line.trim() == "### Quota Limits") {
        let first: String = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("Antigravity sent an empty /usage reply")
            .chars()
            .take(160)
            .collect();
        return AiUsage::state("unavailable", &first);
    }
    let mut windows = Vec::new();
    let mut group: Option<String> = None;
    for line in lines.take_while(|line| !line.trim_start().starts_with("### ")) {
        let indent = line.len() - line.trim_start().len();
        let Some(inner) = line.trim().strip_prefix("- **") else {
            continue;
        };
        let Some((name, rest)) = inner.split_once("**") else {
            continue;
        };
        let rest = rest.trim();
        if rest.is_empty() {
            if indent == 0 {
                group = Some(name.trim().to_string());
            }
            continue;
        }
        let Some(name) = name.trim().strip_suffix(':') else {
            continue;
        };
        let (amount, reset) = match rest
            .strip_suffix(')')
            .and_then(|value| value.split_once(" (resets "))
        {
            Some((amount, reset)) => (amount, Some(reset)),
            None => (rest, None),
        };
        let Some(remaining) = amount
            .strip_suffix("% remaining")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| (0.0..=100.0).contains(value))
        else {
            continue;
        };
        windows.push(AiUsageWindow {
            label: match (&group, indent) {
                (Some(group), 1..) => format!("{group} · {}", name.trim()),
                _ => name.trim().to_string(),
            },
            percent: 100.0 - remaining,
            resets_at: reset.and_then(reset_iso),
        });
    }
    if windows.is_empty() {
        return AiUsage::state("unavailable", "Antigravity listed no quota limits");
    }
    windows.sort_by(|a, b| b.percent.total_cmp(&a.percent));
    AiUsage {
        status: "ok".to_string(),
        plan: None,
        windows,
        message: None,
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
