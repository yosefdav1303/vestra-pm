use super::*;
use serde_json::json;

#[test]
fn ollama_tags_become_model_names() {
    let data = json!({ "models": [{ "name": "qwen3:8b" }, { "name": "llama3.1" }, { "name": "llama3.1" }] });
    assert_eq!(listed("ollama", &data), vec!["llama3.1", "qwen3:8b"]);
}

#[test]
fn openai_shape_reads_ids() {
    let data = json!({ "data": [{ "id": "gpt-4o-mini" }, { "id": "gpt-4o" }] });
    assert_eq!(listed("openai", &data), vec!["gpt-4o", "gpt-4o-mini"]);
}

#[test]
fn google_keeps_only_models_that_generate_content() {
    let data = json!({ "models": [
        { "name": "models/gemini-2.0-flash", "supportedGenerationMethods": ["generateContent"] },
        { "name": "models/embedding-001", "supportedGenerationMethods": ["embedContent"] }
    ] });
    assert_eq!(listed("google", &data), vec!["gemini-2.0-flash"]);
}

#[test]
fn an_answer_without_a_list_is_empty() {
    assert!(listed("openai", &json!({ "error": "no" })).is_empty());
}

#[test]
fn a_key_is_never_sent_over_plain_http_to_another_machine() {
    assert!(ask("openai", "http://example.com/v1", Some("secret")).is_empty());
}
