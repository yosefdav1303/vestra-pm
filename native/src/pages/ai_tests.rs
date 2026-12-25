use super::*;

fn route(kind: &str, base: &str) -> Route {
    Route {
        name: String::new(),
        kind: kind.to_owned(),
        base: base.to_owned(),
        model: "m".to_owned(),
        key: None,
        context_size: None,
    }
}

#[test]
fn each_kind_gets_its_own_request_and_answer_shape() {
    let (url, body) = request(&route("anthropic", kind_base("anthropic")), "sys", "hi");
    assert_eq!(url, "https://api.anthropic.com/v1/messages");
    assert!(body["system"] == "sys" && body["messages"][0]["content"] == "hi");
    let (url, body) = request(&route("google", kind_base("google")), "sys", "hi");
    assert!(url.ends_with("/v1beta/models/m:generateContent"));
    assert_eq!(body["contents"][0]["parts"][0]["text"], "hi");
    let (url, body) = request(&route("openai", "https://api.openai.com/v1/"), "sys", "hi");
    assert_eq!(url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(body["messages"][1]["content"], "hi");
    let (url, _) = request(&route("ollama", "http://localhost:11434"), "sys", "hi");
    assert_eq!(url, "http://localhost:11434/v1/chat/completions");
    assert_eq!(
        answer_text(
            "anthropic",
            &serde_json::json!({ "content": [{ "text": "a" }, { "text": "b" }] })
        ),
        "a\nb"
    );
    assert_eq!(
        answer_text(
            "google",
            &serde_json::json!({ "candidates": [{ "content": { "parts": [{ "text": "g" }] } }] })
        ),
        "g"
    );
    assert_eq!(
        answer_text(
            "openai",
            &serde_json::json!({ "choices": [{ "message": { "content": "o" } }] })
        ),
        "o"
    );
}

#[test]
fn a_key_is_only_sent_over_https_or_to_this_computer() {
    assert!(safe("https://example.com/v1", true).is_ok());
    assert!(safe("http://localhost:11434", true).is_ok());
    assert!(safe("http://127.0.0.1:8080/v1", true).is_ok());
    assert!(safe("http://[::1]:8080", true).is_ok());
    assert!(safe("http://example.com/v1", false).is_ok());
    assert!(safe("http://example.com/v1", true).is_err());
    assert!(safe("http://localhost.evil.com", true).is_err());
    assert!(safe("ftp://example.com", false).is_err());
    assert!(safe("https://", false).is_err());
    assert!(safe("", false).is_err());
}

#[test]
fn pictures_join_the_question_in_each_providers_shape() {
    let images = [crate::acp::AiImageInput {
        mime_type: "image/png".to_owned(),
        data: "QUJD".to_owned(),
    }];
    let (_, mut body) = request(&route("anthropic", kind_base("anthropic")), "sys", "hi");
    picture("anthropic", &mut body, &images);
    assert_eq!(body["messages"][0]["content"][0]["text"], "hi");
    assert_eq!(body["messages"][0]["content"][1]["source"]["data"], "QUJD");
    let (_, mut body) = request(&route("google", kind_base("google")), "sys", "hi");
    picture("google", &mut body, &images);
    assert_eq!(
        body["contents"][0]["parts"][1]["inline_data"]["mime_type"],
        "image/png"
    );
    let (_, mut body) = request(&route("ollama", "http://localhost:11434"), "sys", "hi");
    picture("ollama", &mut body, &images);
    assert_eq!(body["messages"][1]["content"][0]["text"], "hi");
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,QUJD"
    );
    let (_, mut plain) = request(&route("openai", "https://api.openai.com/v1"), "sys", "hi");
    picture("openai", &mut plain, &[]);
    assert_eq!(plain["messages"][1]["content"], "hi");
}

#[test]
fn a_host_without_an_address_is_named_without_the_raw_error() {
    let failed = |url: &str| {
        let agent = ureq::AgentBuilder::new()
            .resolver(|_: &str| {
                Err::<Vec<std::net::SocketAddr>, _>(std::io::Error::other("os error 11001"))
            })
            .build();
        match agent.get(url).call() {
            Err(ureq::Error::Transport(error)) => unreachable(&error),
            _ => panic!("{url} should not connect"),
        }
    };
    let words = failed("https://router.example/v1/chat/completions");
    assert!(words.contains("router.example") && words.contains("Settings"));
    for raw in ["Dns Failed", "os error", "https://", "/v1"] {
        assert!(!words.contains(raw), "{words}");
    }
    // Any other failure still says what went wrong.
    assert!(failed("ftp://router.example/").contains("ftp"));
}
