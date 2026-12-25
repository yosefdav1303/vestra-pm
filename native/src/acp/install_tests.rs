use super::*;

const AGENT: &str = include_str!("../../../scripts/fake-ai/agent.mjs");

/// Vestra installs one connector per provider at a time, so these tests take turns.
static TURN: Mutex<()> = Mutex::new(());

/// A folder that holds a fake connector, as npm would have written it.
struct Fake {
    dir: tempfile::TempDir,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            dir: tempfile::tempdir().unwrap(),
            _turn: TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn signed(&self) -> PathBuf {
        self.root().join("signed-in")
    }

    /// Writes a connector into `home`; `whole` adds the provider's own program.
    fn write(&self, home: &Path, version: &str, models: &[&str], broken: bool, whole: bool) {
        let modules = home.join("node_modules");
        let (bin, fake) = (modules.join(".bin"), modules.join(".fake"));
        let package = modules.join("@agentclientprotocol/codex-acp");
        for dir in [&bin, &fake, &package] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(fake.join("agent.mjs"), AGENT).unwrap();
        let about = json!({ "models": models, "signed": self.signed(), "broken": broken });
        std::fs::write(fake.join("fake.json"), about.to_string()).unwrap();
        let about = json!({ "version": version }).to_string();
        std::fs::write(package.join("package.json"), about).unwrap();
        let shim = npm_bin(home, "codex-acp");
        if cfg!(windows) {
            std::fs::write(&shim, "@node \"%~dp0..\\.fake\\agent.mjs\" %*\r\n").unwrap();
        } else {
            std::fs::write(&shim, "#!/bin/sh\nexec node \"$(dirname \"$0\")/../.fake/agent.mjs\"\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        if whole {
            let (os, file) = if cfg!(windows) { ("win32", "codex.exe") } else if cfg!(target_os = "macos") { ("darwin", "codex") } else { ("linux", "codex") };
            let bin = modules.join(format!("@openai/codex-{os}-x64/vendor/any/bin"));
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join(file), "program").unwrap();
        }
    }

    fn sign_in(&self) {
        std::fs::write(self.signed(), "").unwrap();
    }
}

#[test]
fn a_folder_without_the_providers_program_is_not_installed() {
    let fake = Fake::new();
    let home = fake.root().join("chatgpt");
    fake.write(&home, "2.12.1", &["a"], false, false);
    assert!(!installed(fake.root(), "chatgpt"));
    fake.write(&home, "2.12.1", &["a"], false, true);
    assert!(installed(fake.root(), "chatgpt"));
}

#[test]
fn a_model_that_is_gone_is_named_and_nothing_else_answers() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["new", "newer"], false, true);
    fake.sign_in();
    let said = ask(fake.root(), "chatgpt", "retired", "Hi").unwrap_err();
    assert!(said.contains("retired"), "{said}");
    assert_eq!(ask(fake.root(), "chatgpt", "newer", "Hi").unwrap().text, "Answer from newer");
    assert_eq!(ask(fake.root(), "chatgpt", "", "Hi").unwrap().text, "Answer from new");
    drop_ask_clients("chatgpt");
}

fn never() -> bool {
    false
}

/// The connector answers a question, so it is whole and running.
fn answers(fake: &Fake) -> String {
    ask(fake.root(), "chatgpt", "", "Hi").map_or_else(|error| error, |answer| answer.text)
}

#[test]
fn a_broken_download_is_tried_again_and_then_used() {
    let fake = Fake::new();
    let tries = std::cell::Cell::new(0);
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            tries.set(tries.get() + 1);
            fake.write(home, "2.12.1", &["a"], false, tries.get() == 3);
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    );
    assert!(placed.is_ok(), "{placed:?}");
    assert_eq!(tries.get(), 3);
    assert!(installed(fake.root(), "chatgpt"));
    let left: Vec<_> = std::fs::read_dir(fake.root())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".new") || name.contains(".old"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Windows refuses to move a folder while a virus scanner or a backup reads a file in it.
#[test]
fn a_download_that_another_program_keeps_open_is_still_used() {
    let fake = Fake::new();
    fake.sign_in();
    let held = std::cell::RefCell::new(None);
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            fake.write(home, "2.17.0", &["a"], false, true);
            let file = home.join("node_modules/.fake/fake.json");
            *held.borrow_mut() = Some(std::fs::File::open(file).unwrap());
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    );
    assert!(placed.is_ok(), "{placed:?}");
    assert!(installed(fake.root(), "chatgpt"));
    assert_eq!(version(fake.root(), "chatgpt").as_deref(), Some("2.17.0"));
    assert_eq!(answers(&fake), "Answer from a");
    drop_ask_clients("chatgpt");
}

#[test]
fn a_download_that_met_a_file_in_use_is_tried_again() {
    let fake = Fake::new();
    let tries = std::cell::Cell::new(0);
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            tries.set(tries.get() + 1);
            fake.write(home, "2.12.1", &["a"], false, true);
            if tries.get() == 1 {
                return Err("npm error code EBUSY\nnpm error syscall rename".to_owned());
            }
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    );
    assert!(placed.is_ok(), "{placed:?}");
    assert_eq!(tries.get(), 2);
}

/// A folder counts as a connector once npm's starter is in it, so a copy brings that last.
#[test]
fn a_copy_that_is_cut_short_does_not_count_as_installed() {
    let fake = Fake::new();
    let (from, to) = (fake.root().join("from"), fake.root().join("chatgpt"));
    fake.write(&from, "2.12.1", &["a"], false, true);
    let blocked = to.join("node_modules/.fake/agent.mjs");
    std::fs::create_dir_all(&blocked).unwrap();
    assert!(copy_folder(&from, &to).is_err());
    assert!(agent(fake.root(), "chatgpt").is_none());
    std::fs::remove_dir(&blocked).unwrap();
    copy_folder(&from, &to).unwrap();
    assert!(installed(fake.root(), "chatgpt"));
}

#[test]
fn a_failed_download_leaves_the_working_connector_alone() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["old"], false, true);
    fake.sign_in();
    for (fetched, said) in [
        (Ok(()), errors::INCOMPLETE),
        (Err("npm error code ENOTFOUND"), errors::OFFLINE),
    ] {
        let placed = place(
            fake.root(),
            "chatgpt",
            &never,
            &|home| {
                fake.write(home, "2.17.0", &["new"], false, false);
                fetched.map_err(str::to_owned)
            },
            &|_| Ok(()),
        );
        assert_eq!(placed.unwrap_err(), said);
        assert_eq!(answers(&fake), "Answer from old");
    }
    drop_ask_clients("chatgpt");
}

#[test]
fn a_half_finished_folder_is_replaced() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["old"], false, false);
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            fake.write(home, "2.12.1", &["new"], false, true);
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    );
    assert!(!placed.unwrap().signed_in);
    assert!(installed(fake.root(), "chatgpt"));
}

#[test]
fn a_release_that_does_not_start_never_replaces_the_working_one() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["old"], false, true);
    fake.sign_in();
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            fake.write(home, "2.17.0", &["new"], true, true);
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    );
    assert_eq!(placed.unwrap_err(), errors::STOPPED);
    assert_eq!(version(fake.root(), "chatgpt").as_deref(), Some("2.12.1"));
    assert_eq!(answers(&fake), "Answer from old");
    drop_ask_clients("chatgpt");
}

#[test]
fn a_new_release_replaces_a_connector_that_is_kept_running() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["old"], false, true);
    fake.sign_in();
    assert_eq!(answers(&fake), "Answer from old");
    let placed = place(
        fake.root(),
        "chatgpt",
        &never,
        &|home| {
            fake.write(home, "2.17.0", &["old", "new"], false, true);
            Ok(())
        },
        &|stage| status(stage, "chatgpt"),
    )
    .unwrap();
    assert!(placed.signed_in);
    assert_eq!(placed.models.len(), 2);
    assert_eq!(version(fake.root(), "chatgpt").as_deref(), Some("2.17.0"));
    assert_eq!(ask(fake.root(), "chatgpt", "new", "Hi").unwrap().text, "Answer from new");
    drop_ask_clients("chatgpt");
}

#[test]
fn a_swap_waits_for_the_running_answer() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["old"], false, true);
    let gate = gate(fake.root(), "chatgpt");
    let answering = gate.read().unwrap();
    let root = fake.root().to_owned();
    std::thread::scope(|scope| {
        let swapping = scope.spawn(|| {
            place(
                &root,
                "chatgpt",
                &never,
                &|home| {
                    fake.write(home, "2.17.0", &["new"], false, true);
                    Ok(())
                },
                &|_| Ok(()),
            )
        });
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(version(&root, "chatgpt").as_deref(), Some("2.12.1"));
        drop(answering);
        swapping.join().unwrap().unwrap();
    });
    assert_eq!(version(&root, "chatgpt").as_deref(), Some("2.17.0"));
}

#[test]
fn cancel_stops_before_anything_is_replaced() {
    let fake = Fake::new();
    let placed = place(
        fake.root(),
        "chatgpt",
        &|| true,
        &|_| panic!("nothing is downloaded after Cancel"),
        &|_| Ok(()),
    );
    assert_eq!(placed.unwrap_err(), errors::CANCELLED);
}

#[test]
fn a_swap_cut_short_is_undone_at_the_next_start() {
    let fake = Fake::new();
    fake.write(&fake.root().join(".chatgpt.old-7"), "2.12.1", &["old"], false, true);
    assert!(!installed(fake.root(), "chatgpt"));
    recover(fake.root(), "chatgpt");
    assert!(installed(fake.root(), "chatgpt"));
}

#[test]
fn connect_signs_in_once_and_lists_the_models() {
    let fake = Fake::new();
    fake.write(&fake.root().join("chatgpt"), "2.12.1", &["a", "b"], false, true);
    let slot = begin("chatgpt", false).unwrap();
    assert!(connecting("chatgpt") && working(), "the card is busy before any work starts");
    assert!(begin("chatgpt", false).is_none(), "a second press starts nothing");
    let now = connect(fake.root(), &slot).unwrap();
    drop(slot);
    assert!(!connecting("chatgpt"));
    assert!(now.signed_in && fake.signed().exists());
    assert_eq!(now.models.len(), 2);
    assert!(!connecting("chatgpt"));
}

#[test]
fn only_plain_releases_that_are_higher_count_as_newer() {
    assert!(is_newer("2.17.0", Some("2.12.1")));
    assert!(is_newer("2.9.10", Some("2.9.9")));
    assert!(is_newer("2.12.1", None));
    assert!(!is_newer("2.12.1", Some("2.12.1")));
    assert!(!is_newer("2.9.0", Some("2.12.1")));
    for odd in ["3.0.0-beta.1", "3.0", "3.0.0.1", "3.0.0 & calc", "", "..", "+3.0.0"] {
        assert!(!is_newer(odd, Some("2.12.1")), "{odd}");
    }
}

#[test]
fn the_registry_names_the_newest_release_or_says_it_could_not_be_reached() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        let mut asked = String::new();
        BufReader::new(&socket).read_line(&mut asked).unwrap();
        let body = r#"{"version":"2.17.0"}"#;
        let size = body.len();
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n{body}").unwrap();
        asked
    });
    assert_eq!(newest_at(&url, "chatgpt").unwrap(), "2.17.0");
    assert!(served.join().unwrap().contains("/@agentclientprotocol/codex-acp/latest"));
    assert_eq!(newest_at(&url, "chatgpt").unwrap_err(), errors::REGISTRY);
}

#[test]
fn known_failures_become_one_sentence_and_unknown_ones_keep_no_trace() {
    let npm = "code ENOTFOUND\nrequest to https://registry.npmjs.org failed";
    assert_eq!(errors::plain(npm), (errors::OFFLINE, None));
    assert_eq!(errors::plain("ENOSPC: no space left").0, errors::NO_SPACE);
    let node = "Error: Missing optional dependency @openai/codex-win32-x64\n    at file:///C:/x.mjs:9:7";
    assert_eq!(errors::plain(node), (errors::INCOMPLETE, None));
    assert_eq!(errors::plain(errors::LOGIN_LATE).0, errors::LOGIN_LATE);
    assert_eq!(errors::plain("Internal error"), (errors::UNKNOWN, None));
    let odd = "code E403\nForbidden\n    at Object.<anonymous> (a.js:1:1)\nnode:internal/x:1";
    let (said, detail) = errors::plain(odd);
    assert_eq!(said, errors::UNKNOWN);
    assert_eq!(detail.unwrap(), "code E403\nForbidden");
}

#[test]
fn a_chat_never_shows_a_trace() {
    let said = errors::in_chat("Error: boom\n    at Object.<anonymous> (a.js:1:1)");
    assert_eq!(said, "Error: boom");
    assert!(!errors::in_chat("Internal error").contains("Internal"));
    assert!(errors::in_chat(errors::STOPPED).contains("Settings"));
    assert_eq!(errors::in_chat("You have reached your limit"), "You have reached your limit");
}

#[test]
fn a_sign_in_page_says_which_port_it_returns_to() {
    let url = "https://auth.example.com/a?redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fcb&x=1";
    assert_eq!(return_port(url), Some(1455));
    assert_eq!(return_port("https://a.example/?redirect_uri=https%3A%2F%2Fb.example%3A99%2F"), None);
    assert_eq!(return_port("https://a.example/device"), None);
}
