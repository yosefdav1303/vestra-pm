//! The Vestra Bot composer is one row, like Grok Bot: + , the text field, the model
//! picker, then Send. The app lays itself out headless (--tree) in a scratch workspace.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(root: &Path, args: &[&str]) {
    let status = Command::new(env!("CARGO_BIN_EXE_vestra-native"))
        .arg("assistant")
        .arg("--")
        .args(args)
        .arg("--settle")
        .env("XDG_DATA_HOME", root)
        .env("APPDATA", root)
        .env("HOME", root)
        .env("VESTRA_WORKSPACE_ROOT", root.join("ws"))
        .status()
        .expect("start vestra-native headless");
    assert!(status.success(), "headless run failed: {status}");
}

/// A scratch workspace past the welcome card, plus the laid-out tree of the composer.
fn composer_tree(name: &str, script: Option<&Path>) -> (Scratch, serde_json::Value) {
    let root = std::env::temp_dir().join(format!("vestra-composer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let scratch = Scratch(root.clone());
    let tree = root.join("tree.json");
    let tree_arg = tree.to_string_lossy().into_owned();
    run(&root, &["--tree", &tree_arg]);
    let db = root.join("ws/.vestra/workspace.db");
    let connection = rusqlite::Connection::open(db).unwrap();
    connection
        .execute(
            "insert or replace into settings (key, value, updated_at) values ('native.onboarded', '1', 0)",
            [],
        )
        .unwrap();
    drop(connection);
    match script {
        Some(script) => {
            let script = script.to_string_lossy().into_owned();
            run(&root, &["--script", &script, "--tree", &tree_arg]);
        }
        None => run(&root, &["--tree", &tree_arg]),
    }
    let json = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    (scratch, json)
}

fn find<'a>(node: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if node["key"] == key {
        return Some(node);
    }
    node["children"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|child| find(child, key))
}

/// [x, y, w, h] of the element with this key.
fn bounds(tree: &serde_json::Value, key: &str) -> [f64; 4] {
    let node = find(&tree["accessibility"], key).unwrap_or_else(|| panic!("{key} is on screen"));
    let b = node["bounds"].as_array().unwrap();
    std::array::from_fn(|i| b[i].as_f64().unwrap())
}

fn model(tree: &serde_json::Value) -> [f64; 4] {
    if find(&tree["accessibility"], "chat-model").is_some() {
        bounds(tree, "chat-model")
    } else {
        bounds(tree, "chat-connect")
    }
}

fn middle_y(b: [f64; 4]) -> f64 {
    b[1] + b[3] / 2.0
}

#[test]
fn idle_composer_is_one_row_plus_input_model_send() {
    let (_scratch, tree) = composer_tree("idle", None);
    let card = bounds(&tree, "chat-composer-card");
    let plus = bounds(&tree, "bot-tools");
    let input = bounds(&tree, "chat-input");
    let model = model(&tree);
    let send = bounds(&tree, "ask");

    // Left to right: + , text field, model picker, Send.
    assert!(plus[0] + plus[2] <= input[0] + 0.5, "+ is left of the field: {plus:?} {input:?}");
    assert!(input[0] + input[2] <= model[0] + 0.5, "field is left of the model: {input:?} {model:?}");
    assert!(model[0] + model[2] <= send[0] + 0.5, "model is left of Send: {model:?} {send:?}");

    // All four share one line.
    let line = middle_y(plus);
    for (name, b) in [("field", input), ("model", model), ("Send", send)] {
        assert!(
            (middle_y(b) - line).abs() <= 4.0,
            "{name} sits on the + line: {b:?} vs + {plus:?}"
        );
    }

    // One compact row: padding above and below, nothing stacked under the field.
    assert!(
        card[3] <= input[3].max(plus[3]) + 14.0 + 12.0 + 2.0 + 1.0,
        "composer card is one row tall: card {card:?}, field {input:?}"
    );
}

#[test]
fn multiline_text_grows_the_field_and_keeps_the_controls_on_its_row() {
    let dir = std::env::temp_dir().join(format!("vestra-composer-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("multiline.json");
    std::fs::write(
        &script,
        r#"[{"t":0.1,"focus_key":"chat-input"},{"t":0.2,"type":"type","text":"satu"},
            {"t":0.4,"type":"key","name":"Enter","shift":true},{"t":0.5,"type":"type","text":"dua"},
            {"t":0.6,"type":"key","name":"Enter","shift":true},{"t":0.7,"type":"type","text":"tiga"}]"#,
    )
    .unwrap();
    let (_scratch, tree) = composer_tree("multiline", Some(&script));
    let _ = std::fs::remove_dir_all(&dir);
    let plus = bounds(&tree, "bot-tools");
    let input = bounds(&tree, "chat-input");
    let send = bounds(&tree, "ask");
    assert!(input[3] > 50.0, "three lines grow the field: {input:?}");
    assert!(plus[0] + plus[2] <= input[0] + 0.5, "+ stays left of the field: {plus:?} {input:?}");
    assert!(input[0] + input[2] <= send[0] + 0.5, "Send stays right of the field: {input:?} {send:?}");
    // The controls stay within the grown field's height, on the same row.
    for (name, b) in [("+", plus), ("Send", send)] {
        assert!(
            b[1] >= input[1] - 4.0 && b[1] + b[3] <= input[1] + input[3] + 4.0,
            "{name} stays on the field's row: {b:?} vs field {input:?}"
        );
    }
}
