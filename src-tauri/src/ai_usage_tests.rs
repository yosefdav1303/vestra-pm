use super::*;
use serde_json::json;

#[test]
fn codex_limits_become_two_windows() {
    let usage = codex_usage(&json!({ "rateLimits": {
        "planType": "plus",
        "primary": { "usedPercent": 38.0, "windowDurationMins": 300, "resetsAt": 1796100000 },
        "secondary": { "usedPercent": 71.5, "windowDurationMins": 10080, "resetsAt": 1796500000 },
    } }));
    assert_eq!(usage.status, "ok");
    assert_eq!(usage.plan.as_deref(), Some("plus"));
    assert_eq!(usage.windows[0].label, "5-hour limit");
    assert_eq!(usage.windows[0].resets_at.as_deref(), Some("1796100000"));
    assert_eq!(usage.windows[1].label, "Weekly limit");
    assert_eq!(usage.windows[1].percent, 71.5);
}

#[test]
fn codex_reads_the_bucket_form_and_reports_nothing_honestly() {
    let usage = codex_usage(&json!({ "rateLimitsByLimitId": { "codex": {
        "primary": { "usedPercent": 140.0 },
    } } }));
    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].percent, 100.0);
    assert_eq!(codex_usage(&json!({})).status, "unavailable");
}

#[test]
fn claude_reads_new_and_old_shapes() {
    let new = claude_usage(
        r#"{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{"limits":[{"kind":"session","group":"session","percent":93,"resets_at":"2026-12-01T05:05:00Z"},{"kind":"weekly_scoped","group":"weekly","scope":"Opus","percent":24}]}}"#,
    );
    assert_eq!(new.status, "ok");
    assert_eq!(new.plan.as_deref(), Some("pro"));
    assert_eq!(new.windows[0].label, "5-hour limit");
    assert_eq!(new.windows[1].label, "Weekly limit · Opus");
    let old = claude_usage(
        r#"{"subscription_type":"max","rate_limits":{"five_hour":{"utilization":12,"resets_at":"x"},"seven_day":{"utilization":40}}}"#,
    );
    assert_eq!(old.windows.len(), 2);
    assert_eq!(old.windows[1].label, "Weekly limit");
}

#[test]
fn claude_without_a_login_is_signed_out() {
    let none = claude_usage(r#"{"subscription_type":null,"rate_limits_available":false}"#);
    assert_eq!(none.status, "signed_out");
    assert_eq!(claude_usage(r#"{"error":"boom"}"#).status, "error");
    assert_eq!(claude_usage("").status, "error");
}

#[test]
fn antigravity_usage_reply_becomes_windows() {
    let reply = "## Usage\n\n### Quota Limits\n- **Gemini**\n  - **Gemini 3 Pro:** 55% remaining (resets Dec 04, 2026, 16:00 UTC)\n  - **Flash:** 100% remaining\n- **Claude Sonnet:** 88% remaining\n### Other\n- **Ignored:** 1% remaining\n";
    let usage = antigravity_usage(reply);
    assert_eq!(usage.status, "ok");
    assert_eq!(usage.windows.len(), 3);
    assert_eq!(usage.windows[0].label, "Gemini · Gemini 3 Pro");
    assert_eq!(usage.windows[0].percent, 45.0);
    assert_eq!(
        usage.windows[0].resets_at.as_deref(),
        Some("2026-12-04T16:00:00Z")
    );
    assert_eq!(usage.windows[1].label, "Claude Sonnet");
}

#[test]
fn antigravity_reply_without_quota_is_unavailable() {
    let usage = antigravity_usage("Sign in to see usage.");
    assert_eq!(usage.status, "unavailable");
    assert_eq!(usage.message.as_deref(), Some("Sign in to see usage."));
}

#[test]
fn codex_keeps_every_bucket() {
    let usage = codex_usage(&json!({ "rateLimitsByLimitId": {
        "codex": { "primary": { "usedPercent": 10.0, "windowDurationMins": 300 } },
        "codex_other": {
            "limitName": "GPT-5.3-Codex-Spark",
            "primary": { "usedPercent": 95.0, "windowDurationMins": 10080 },
        },
    } }));
    assert_eq!(usage.windows.len(), 2);
    assert_eq!(usage.windows[0].label, "5-hour limit");
    assert_eq!(usage.windows[1].label, "Weekly limit · GPT-5.3-Codex-Spark");
}

#[test]
fn claude_adds_model_scoped_windows() {
    let usage = claude_usage(
        r#"{"subscription_type":"max","rate_limits":{"five_hour":{"utilization":12},"model_scoped":[{"display_name":"Fable","utilization":81,"resets_at":null}]}}"#,
    );
    assert_eq!(usage.windows.len(), 2);
    assert_eq!(usage.windows[1].label, "Weekly limit · Fable");
    assert_eq!(usage.windows[1].percent, 81.0);
}

#[test]
fn codex_windows_are_named_by_their_length() {
    let usage = codex_usage(&json!({ "rateLimits": {
        "primary": { "usedPercent": 5.0, "windowDurationMins": 60 },
        "secondary": { "usedPercent": 6.0, "windowDurationMins": 120 },
    } }));
    assert_eq!(usage.windows[0].label, "1-hour limit");
    assert_eq!(usage.windows[1].label, "2-hour limit");
}
