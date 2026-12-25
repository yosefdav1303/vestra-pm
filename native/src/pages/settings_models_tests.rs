use super::*;
use serde_json::json;

#[test]
fn ollama_tags_become_model_names() {
    let data = json!({ "models": [{ "name": "qwen3:8b" }, { "name": "llama3.1" }, { "name": "llama3.1" }] });
    let ids: Vec<_> = listed("ollama", &data)
        .into_iter()
        .map(|model| model.id)
        .collect();
    assert_eq!(ids, vec!["llama3.1", "qwen3:8b"]);
}

#[test]
fn openai_shape_reads_ids() {
    let data = json!({ "data": [{ "id": "gpt-4o-mini" }, { "id": "gpt-4o" }] });
    let ids: Vec<_> = listed("openai", &data)
        .into_iter()
        .map(|model| model.id)
        .collect();
    assert_eq!(ids, vec!["gpt-4o", "gpt-4o-mini"]);
}

#[test]
fn google_keeps_only_models_that_generate_content() {
    let data = json!({ "models": [
        { "name": "models/gemini-2.0-flash", "supportedGenerationMethods": ["generateContent"] },
        { "name": "models/embedding-001", "supportedGenerationMethods": ["embedContent"] }
    ] });
    let ids: Vec<_> = listed("google", &data)
        .into_iter()
        .map(|model| model.id)
        .collect();
    assert_eq!(ids, vec!["gemini-2.0-flash"]);
}

#[test]
fn an_answer_without_a_list_is_empty() {
    assert!(listed("openai", &json!({ "error": "no" })).is_empty());
}

#[test]
fn a_key_is_never_sent_over_plain_http_to_another_machine() {
    assert!(ask("openai", "http://example.com/v1", Some("secret")).is_empty());
}

#[test]
fn router_context_lengths_are_kept() {
    let data = json!({ "data": [
        { "id": "deepseek-v4.1-flash", "context_length": 128000 },
        { "id": "router-model", "top_provider": { "context_length": "64k" } }
    ] });
    let models = listed("openai", &data);
    assert_eq!(models[0].context, Some(128000));
    assert_eq!(models[1].context, Some(64000));
}

fn models(ids: &[&str]) -> Vec<ModelInfo> {
    let data: Vec<_> = ids.iter().map(|id| json!({ "id": id })).collect();
    listed("openai", &json!({ "data": data }))
}

fn chat_ids(kind: &str, ids: &[&str]) -> Vec<String> {
    let list = models(ids);
    let found = for_chat(kind, &list);
    found.into_iter().map(|model| model.id.clone()).collect()
}

#[test]
fn a_key_offers_only_models_that_chat_and_the_newest_first() {
    let openai = [
        "gpt-4o",
        "gpt-4o-2024-08-06",
        "gpt-4o-audio-preview",
        "gpt-4.1-mini",
        "gpt-5.5",
        "gpt-5.5-pro",
        "gpt-5.5-codex",
        "gpt-image-1",
        "o4-mini",
        "omni-moderation-latest",
        "text-embedding-3-large",
        "whisper-1",
        "gpt-3.5-turbo-16k",
    ];
    let shown = chat_ids("openai", &openai);
    assert_eq!(
        shown,
        [
            "gpt-5.5",
            "gpt-4.1-mini",
            "gpt-4o",
            "o4-mini",
            "gpt-3.5-turbo-16k"
        ]
    );
    let google = [
        "gemini-2.5-pro",
        "gemini-3-flash",
        "gemini-2.5-flash-preview-tts",
    ];
    assert_eq!(
        chat_ids("google", &google),
        ["gemini-3-flash", "gemini-2.5-pro"]
    );
    let claude = ["claude-opus-4-1-20250805", "claude-sonnet-4-5-20250929"];
    assert_eq!(
        chat_ids("anthropic", &claude),
        ["claude-sonnet-4-5-20250929", "claude-opus-4-1-20250805"]
    );
}

#[test]
fn a_new_key_starts_in_the_middle_price_class() {
    let start = |kind: &str, ids: &[&str]| starting(kind, &models(ids)).unwrap_or_default();
    assert_eq!(
        start("openai", &["gpt-5.5", "gpt-5.5-mini", "gpt-4o-mini"]),
        "gpt-5.5-mini"
    );
    assert_eq!(
        start("anthropic", &["claude-opus-5-6", "claude-sonnet-5-6"]),
        "claude-sonnet-5-6"
    );
    let google = [
        "gemini-3-flash-lite",
        "gemini-3-flash-preview",
        "gemini-2.5-flash",
    ];
    assert_eq!(start("google", &google), "gemini-2.5-flash");
    assert_eq!(
        start("anthropic", &["claude-haiku-5-5"]),
        "claude-haiku-5-5"
    );
    assert_eq!(start("openai", &["whisper-1"]), "");
}

#[test]
fn names_for_people_come_from_the_provider() {
    let data =
        json!({ "data": [{ "id": "claude-sonnet-5-6", "display_name": "Claude Sonnet 5.6" }] });
    assert_eq!(listed("anthropic", &data)[0].name, "Claude Sonnet 5.6");
    assert_eq!(models(&["gpt-5.5"])[0].name, "gpt-5.5");
}
