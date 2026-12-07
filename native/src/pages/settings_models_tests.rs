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
