use super::*;

#[test]
fn finds_a_program_on_the_given_path_only() {
    let dir = std::env::temp_dir().join(format!("vestra-ai-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let name = if cfg!(windows) { "npm.cmd" } else { "npm" };
    std::fs::write(dir.join(name), "").unwrap();
    let path = dir.display().to_string();
    assert_eq!(find_program("npm", &path), Some(dir.join(name)));
    assert_eq!(find_program("node", &path), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reads_models_from_both_session_shapes() {
    let listed = json!({ "models": {
        "currentModelId": "b",
        "availableModels": [{ "modelId": "a", "name": "A" }, { "modelId": "b" }],
    } });
    let (models, current, switch) = session_models(&listed);
    assert_eq!(models.len(), 2);
    assert_eq!(models[1].name, "b");
    assert_eq!(current, "b");
    assert_eq!(switch, ModelSwitch::SetModel);

    let options = json!({ "configOptions": [
        { "id": "effort", "category": "thought_level", "options": [] },
        { "id": "model", "category": "model", "currentValue": "default",
          "options": [{ "value": "default", "name": "Default" }, { "value": "opus", "name": "Opus" }] },
    ] });
    let (models, current, switch) = session_models(&options);
    assert_eq!(
        models[1],
        AiModel {
            id: "opus".into(),
            name: "Opus".into()
        }
    );
    assert_eq!(current, "default");
    assert_eq!(switch, ModelSwitch::ConfigOption("model".into()));

    assert_eq!(session_models(&json!({})).2, ModelSwitch::None);
}

#[test]
fn every_permission_request_is_refused() {
    let asked = json!({ "options": [
        { "optionId": "yes", "kind": "allow_once" },
        { "optionId": "no", "kind": "reject_once" },
    ] });
    assert_eq!(permission_reply(&asked)["outcome"]["optionId"], "no");
    let only_allow = json!({ "options": [{ "optionId": "yes", "kind": "allow_always" }] });
    assert_eq!(
        permission_reply(&only_allow)["outcome"]["outcome"],
        "cancelled"
    );
}

#[test]
fn reads_sign_in_urls_and_answers_elicitations() {
    let direct = json!({ "url": "https://accounts.google.com/oauth" });
    assert_eq!(
        elicitation_url(&direct),
        Some("https://accounts.google.com/oauth")
    );
    let nested = json!({ "mode": { "url": "https://auth.example.com/login" } });
    assert_eq!(
        elicitation_url(&nested),
        Some("https://auth.example.com/login")
    );
    assert_eq!(elicitation_url(&json!({ "url": "file:///tmp/x" })), None);
    assert_eq!(elicitation_reply("accept")["action"], "accept");
    assert!(elicitation_reply("accept").get("content").is_some());
    assert_eq!(elicitation_reply("cancel")["action"], "cancel");
    assert_eq!(
        sign_in_elicitation_reply("claude", &json!({}), &|| false)["action"],
        "cancel"
    );
}

#[test]
fn picks_the_strictest_mode_an_agent_offers() {
    let codex = json!({ "modes": { "currentModeId": "auto", "availableModes": [
        { "id": "read-only" }, { "id": "auto" }, { "id": "full-access" },
    ] } });
    assert_eq!(strict_mode(&codex), Some("read-only"));
    let claude = json!({ "modes": { "currentModeId": "auto", "availableModes": [
        { "id": "default" }, { "id": "auto" },
    ] } });
    assert_eq!(strict_mode(&claude), Some("default"));
    let already = json!({ "modes": { "currentModeId": "default", "availableModes": [
        { "id": "default" },
    ] } });
    assert_eq!(strict_mode(&already), None);
    assert_eq!(strict_mode(&json!({})), None);
}

#[test]
fn one_install_per_provider_at_a_time() {
    let first = Installing::begin("test-provider").unwrap();
    assert!(installing("test-provider"));
    assert!(Installing::begin("test-provider").is_none());
    drop(first);
    assert!(!installing("test-provider"));
    assert!(Installing::begin("test-provider").is_some());
}

#[test]
fn nothing_is_installed_in_an_empty_folder() {
    let dir = std::env::temp_dir().join(format!("vestra-ai-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for provider in ["chatgpt", "claude", "antigravity"] {
        assert!(!installed(&dir, provider));
    }
    assert_eq!(
        status(&dir, "claude").unwrap_err(),
        "Install this provider first"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Terhadap agen sungguhan: `VESTRA_AI_PROBE=<folder ai> cargo test probe -- --ignored --nocapture`.
#[test]
#[ignore]
fn probe_installed_agents() {
    let root = PathBuf::from(std::env::var("VESTRA_AI_PROBE").unwrap());
    for provider in ["chatgpt", "claude", "antigravity"] {
        println!("{provider}: installed={}", installed(&root, provider));
        println!("  status={:?}", status(&root, provider));
        println!("  ask={:?}", ask(&root, provider, "", "Say hi"));
    }
}

#[test]
fn detects_a_provider_program_or_its_data_folder() {
    let home = std::env::temp_dir().join(format!("vestra-detect-{}", std::process::id()));
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let path = bin.display().to_string();
    for provider in ["chatgpt", "claude", "antigravity"] {
        assert!(!detected_in(provider, Some(&home), &path));
    }

    let name = if cfg!(windows) { "codex.cmd" } else { "codex" };
    std::fs::write(bin.join(name), "").unwrap();
    assert!(detected_in("chatgpt", Some(&home), &path));
    assert!(!detected_in("claude", Some(&home), &path));

    std::fs::create_dir_all(home.join(".claude")).unwrap();
    assert!(detected_in("claude", Some(&home), ""));
    std::fs::create_dir_all(home.join(".gemini/antigravity")).unwrap();
    assert!(detected_in("antigravity", None, "") == false);
    assert!(detected_in("antigravity", Some(&home), ""));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn usual_dirs_cover_the_user_folders() {
    let home = std::path::PathBuf::from("/home/u");
    let dirs = usual_dirs(Some(&home), |_| None);
    assert!(dirs.contains(&home.join(".local").join("bin")));
    assert!(dirs.contains(&home.join(".volta").join("bin")));
}

#[test]
fn auth_redirect_accepts_only_loopback_and_rewrites_localhost() {
    assert!(loopback_host("localhost"));
    assert!(loopback_host("127.0.0.1"));
    assert!(loopback_host("[::1]"));
    assert!(!loopback_host("example.com"));
    assert_eq!(
        localhost_as_ipv4("http://localhost:4100/cb?code=x"),
        Some("http://127.0.0.1:4100/cb?code=x".to_string())
    );
    assert_eq!(localhost_as_ipv4("http://127.0.0.1:4100/cb"), None);
}

#[test]
fn reads_auth_urls_from_agent_stderr() {
    let line = "Open the following link to authenticate the ACP server: https://accounts.google.com/o/oauth2/v2/auth?state=x";
    assert_eq!(
        stderr_sign_in_url(line),
        Some("https://accounts.google.com/o/oauth2/v2/auth?state=x")
    );
    assert_eq!(stderr_sign_in_url("unrelated https://example.com"), None);
}

#[cfg(unix)]
#[test]
fn status_selesai_meski_agen_terus_mengirim_notifikasi() {
    let root = std::env::temp_dir().join(format!(
        "vestra-ai-flood-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let bin = root.join("chatgpt/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let agent = bin.join("codex-acp");
    std::fs::write(
        &agent,
        r#"#!/bin/sh
(
  while :; do
    echo '{"jsonrpc":"2.0","method":"auth/status_update","params":{"state":"unauthenticated"}}'
    sleep 0.05
  done
) &
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  if [ -n "$id" ]; then
    echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}"
  fi
done
"#,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&agent).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&agent, permissions).unwrap();
    }

    let (sender, receiver) = std::sync::mpsc::channel();
    let root_for_check = root.clone();
    std::thread::spawn(move || {
        let _ = sender.send(status(&root_for_check, "chatgpt"));
    });
    let checked = receiver
        .recv_timeout(Duration::from_secs(4))
        .expect("status should finish even when notifications never stop");
    assert!(checked.is_ok());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn maps_reasoning_to_agent_effort_values() {
    let values = vec!["low".to_string(), "medium".to_string(), "high".to_string()];
    assert_eq!(reasoning_value("off", &values), Some("low"));
    assert_eq!(reasoning_value("low", &values), Some("low"));
    assert_eq!(reasoning_value("medium", &values), Some("medium"));
    assert_eq!(reasoning_value("high", &values), Some("high"));

    let gemini = vec!["default".to_string(), "high".to_string()];
    assert_eq!(reasoning_value("off", &gemini), Some("default"));
    assert_eq!(reasoning_value("high", &gemini), Some("high"));
    assert_eq!(reasoning_value("medium", &gemini), Some("default"));
}

#[test]
fn finds_thought_level_config_options() {
    let session = json!({ "configOptions": [
        { "id": "model", "category": "model", "options": [] },
        { "id": "thinking", "category": "thought_level", "options": [
            { "value": "low" }, { "value": "high" }
        ] },
    ] });
    let (id, values) = thought_option(&session).unwrap();
    assert_eq!(id, "thinking");
    assert_eq!(values, vec!["low".to_string(), "high".to_string()]);
}

#[test]
fn config_option_response_replaces_model_specific_options() {
    let mut session = json!({ "configOptions": [
        { "id": "effort", "category": "thought_level", "options": [{ "value": "high" }] }
    ] });
    merge_config_options(
        &mut session,
        &json!([{ "id": "effort", "category": "thought_level", "options": [{ "value": "low" }] }]),
    );
    let (_, values) = thought_option(&session).unwrap();
    assert_eq!(values, vec!["low".to_string()]);
}

#[test]
fn notice_separates_answer_text_from_thoughts() {
    let mut command = Command::new(if cfg!(windows) { "cmd" } else { "sh" });
    if cfg!(windows) {
        command.args(["/c", "exit"]);
    } else {
        command.args(["-c", "exit"]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let tree = Tree::hold(&child);
    let (_sender, incoming) = mpsc::channel();
    let events = Arc::new(Mutex::new(Vec::new()));
    let stream_events = events.clone();
    let mut client = Client {
        provider: "test".to_string(),
        child,
        tree,
        signing_in: false,
        stdin,
        incoming,
        next: 0,
        answer: String::new(),
        signed_out: false,
        api_key_login: false,
        used: None,
        size: None,
        commands: Vec::new(),
        stream: Some(Box::new(move |kind, text| {
            stream_events
                .lock()
                .unwrap()
                .push((kind.as_str(), text.to_string()));
        })),
        active_session: Some("s".to_string()),
        close_capable: false,
    };

    for (update, text) in [
        ("agent_thought_chunk", "menalar"),
        ("agent_message_chunk", "jawaban"),
    ] {
        client.notice(&json!({
            "method": "session/update",
            "params": {
                "sessionId": "s",
                "update": {
                    "sessionUpdate": update,
                    "content": { "type": "text", "text": text },
                },
            },
        }));
    }

    assert_eq!(client.answer, "jawaban");
    assert_eq!(
        events.lock().unwrap().as_slice(),
        [
            ("thought", "menalar".to_string()),
            ("text", "jawaban".to_string())
        ]
    );
}

#[test]
fn every_tool_server_of_the_user_is_found_in_a_codex_config() {
    let config = "model = \"x\"\n[mcp_servers.mail]\ncommand = \"a\"\n[mcp_servers.mail.env]\nA = \"b\"\n  [ mcp_servers.\"my.notes\" ]\nmcp_servers.inline = { command = \"c\" }\n# [mcp_servers.off]\n[mcp_servers_other.no]\n";
    assert_eq!(client::tool_servers(config), ["mail", "my.notes", "inline"]);
}

/// A pooled connector backed by a process that waits for one line of input.
fn pooled_idle_agent(root: &Path, prepared: Option<PreparedSession>) -> Arc<Mutex<PooledAskClient>> {
    let agent = if cfg!(windows) {
        Agent { program: "cmd.exe".into(), args: vec!["/d", "/c", "set /p answer="] }
    } else {
        Agent { program: "sh".into(), args: vec!["-c", "read answer"] }
    };
    let mut client = Client::start_persistent(&agent, root, "test").unwrap();
    assert!(client.child.try_wait().unwrap().is_none());
    Arc::new(Mutex::new(PooledAskClient {
        last_used: Instant::now(),
        client,
        cwd: root.to_owned(),
        broken: false,
        prepared,
    }))
}

#[test]
fn idle_connector_releases_only_after_last_caller() {
    let root = tempfile::tempdir().unwrap();
    let entry = pooled_idle_agent(root.path(), None);
    let weak = Arc::downgrade(&entry);
    let key = ask_client_key(root.path(), "test");
    let only_this = |held: &str| held == key;
    ASK_CLIENTS.lock().unwrap().insert(key.clone(), entry.clone());
    expire_idle_where(Duration::ZERO, only_this);
    assert!(ASK_CLIENTS.lock().unwrap().contains_key(&key));
    drop(entry);
    expire_idle_where(Duration::from_secs(60), only_this);
    assert!(weak.upgrade().is_some());
    expire_idle_where(Duration::ZERO, only_this);
    assert!(weak.upgrade().is_none());
}

#[test]
fn idle_connector_is_released_even_after_a_caller_panicked() {
    let root = tempfile::tempdir().unwrap();
    let entry = pooled_idle_agent(root.path(), None);
    let held = entry.clone();
    let _ = std::thread::spawn(move || {
        let _guard = held.lock().unwrap();
        panic!("caller failed while holding the connector");
    })
    .join();
    assert!(entry.is_poisoned());
    let weak = Arc::downgrade(&entry);
    let key = ask_client_key(root.path(), "test");
    ASK_CLIENTS.lock().unwrap().insert(key.clone(), entry);
    expire_idle_where(Duration::ZERO, |held| held == key);
    assert!(weak.upgrade().is_none());
}

#[test]
fn prewarm_replaces_an_agent_that_cannot_close_its_warm_session() {
    let root = tempfile::tempdir().unwrap();
    let entry = pooled_idle_agent(
        root.path(),
        Some(PreparedSession {
            id: "old".into(),
            model: "a".into(),
            reasoning: "off".into(),
        }),
    );
    assert!(!entry.lock().unwrap().client.close_capable);
    let weak = Arc::downgrade(&entry);
    let key = ask_client_key(root.path(), "test");
    ASK_CLIENTS.lock().unwrap().insert(key.clone(), entry);
    // Only a fresh launch can report a missing agent in this empty folder.
    assert_eq!(prewarm(root.path(), "test", "b", "off").unwrap_err(), errors::MISSING);
    assert!(!ASK_CLIENTS.lock().unwrap().contains_key(&key));
    assert!(weak.upgrade().is_none());
}
