use super::*;

#[test]
fn versions_compare_by_number_not_by_text() {
    assert!(is_newer("v0.10.0", "0.9.9"));
    assert!(is_newer("0.7.2", "0.7.1"));
    assert!(!is_newer("v0.7.1", "0.7.1"));
    assert!(!is_newer("0.7", "0.7.0"));
    assert!(!is_newer("nightly", "0.7.0"));
}

#[test]
fn a_download_is_refused_when_its_size_or_checksum_is_off() {
    let bytes = b"installer";
    let digest = format!("sha256:{}", sha256_hex(bytes));
    assert!(verify_download(bytes, 9, Some(&digest)).is_ok());
    assert!(verify_download(bytes, 10, Some(&digest)).is_err());
    assert!(verify_download(bytes, 9, Some("sha256:00")).is_err());
    assert!(verify_download(bytes, 9, None).is_err());
}

#[test]
fn only_an_installer_from_the_vestra_releases_is_taken() {
    let release = serde_json::json!({
        "tag_name": "v9.0.0",
        "html_url": "https://github.com/yosefdav1303/vestra-pm/releases/tag/v9.0.0",
        "body": "notes",
        "assets": [
            {"name": "Vestra_9.0.0_x64-setup.exe", "size": 5,
             "browser_download_url": "https://example.com/Vestra_9.0.0_x64-setup.exe"},
            {"name": "Vestra_9.0.0_x64-setup.exe", "size": 7, "digest": "sha256:ab",
             "browser_download_url": "https://github.com/yosefdav1303/vestra-pm/releases/download/v9.0.0/Vestra_9.0.0_x64-setup.exe"}
        ]
    });
    let info = describe(&release, "0.7.1");
    assert!(info.available);
    assert_eq!(info.latest, "9.0.0");
    assert_eq!(info.size, 7);
    assert!(info.url.starts_with(DOWNLOAD_PREFIX));
}

#[test]
fn release_notes_become_titled_groups_of_plain_lines() {
    let groups = notes(
        "Intro line\n\n## What's new\n- **Notch** follows [the cursor](https://x.y)\n1. `Focus` timer\n```\ncode\n```\n---\n## Empty\n",
    );
    assert_eq!(
        groups,
        vec![
            ("Highlights".to_owned(), vec!["Intro line".to_owned()]),
            (
                "What's new".to_owned(),
                vec![
                    "Notch follows the cursor".to_owned(),
                    "Focus timer".to_owned()
                ]
            ),
        ]
    );
}

#[test]
fn retries_use_server_timing_or_wait_an_hour() {
    assert_eq!(super::retry_time(100, Some("120"), Some("400")), 220);
    assert_eq!(super::retry_time(100, None, Some("400")), 400);
    assert_eq!(super::retry_time(100, None, Some("90")), 3700);
}

const FILES: &str = r#"<li><a href="/yosefdav1303/vestra-pm/releases/download/v9.0.0/notes.txt" rel="nofollow">
<span>sha256:1111111111111111111111111111111111111111111111111111111111111111</span></li>
<li><a href="/yosefdav1303/vestra-pm/releases/download/v9.0.0/Vestra_9.0.0_x64-setup.exe" rel="nofollow">
<span>sha256:91b7fc231035e4d6840ce90ae5ade143d04bb668539d73ef758c6f2e66011991</span></li>"#;

#[test]
fn the_release_page_gives_the_installer_and_its_own_checksum() {
    let asset = installer_in(FILES, "v9.0.0").unwrap();
    assert_eq!(asset["name"], "Vestra_9.0.0_x64-setup.exe");
    assert!(
        asset["digest"]
            .as_str()
            .unwrap()
            .starts_with("sha256:91b7fc")
    );
    assert!(installer_in(FILES, "v9.0.1").is_none());
    assert!(installer_in(&FILES.replace("sha256:91b7", "sha256:zz"), "v9.0.0").is_none());
}

#[test]
fn a_tag_is_read_only_from_a_release_address() {
    let tag = |path: &str| tag_of(&format!("https://github.com/yosefdav1303/vestra-pm/{path}"));
    assert_eq!(tag("releases/tag/v0.8.38").as_deref(), Some("v0.8.38"));
    assert_eq!(tag("releases"), None);
    assert_eq!(tag("releases/tag/nightly"), None);
    assert_eq!(tag("releases/tag/v1.0/../../x"), None);
}

/// Answers each request in turn with one of `replies`, and tells the address to ask.
fn website(replies: Vec<String>) -> String {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/releases", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for reply in replies {
            let (mut caller, _) = server.accept().unwrap();
            let _ = caller.read(&mut [0; 2048]);
            let _ = caller.write_all(reply.as_bytes());
        }
    });
    address
}

#[test]
fn a_limited_api_does_not_hide_a_new_version() {
    let site = website(vec![
        "HTTP/1.1 302 Found\r\nLocation: https://github.com/yosefdav1303/vestra-pm/releases/tag/v9.0.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{FILES}",
            FILES.len()
        ),
    ]);
    let info = describe(&from_pages(&site).unwrap(), "0.8.38");
    assert!(info.available);
    assert_eq!(info.latest, "9.0.0");
    assert!(info.url.starts_with(DOWNLOAD_PREFIX));
    assert!(verify_download(b"other", info.size, info.digest.as_deref()).is_err());
}

#[test]
fn a_release_page_without_its_file_list_still_tells_the_version() {
    let site = website(vec![
        "HTTP/1.1 302 Found\r\nLocation: /yosefdav1303/vestra-pm/releases/tag/v9.0.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
    ]);
    let info = describe(&from_pages(&site).unwrap(), "0.8.38");
    assert!(info.available && !info.installable);
}

#[test]
fn a_later_check_neither_stops_a_download_nor_forgets_a_version() {
    let info = Info {
        latest: "9.0.0".into(),
        available: true,
        ..Info::default()
    };
    let known = State::Known(info.clone());
    let failed = State::Failed("offline".into(), None);
    assert_eq!(settle(State::Downloading(info), known.clone()), None);
    assert_eq!(settle(State::Installing, known.clone()), None);
    assert_eq!(settle(known.clone(), failed.clone()), None);
    assert_eq!(settle(State::Checking, failed.clone()), Some(failed));
    assert_eq!(settle(State::Unchecked, known.clone()), Some(known));
}

#[test]
fn the_app_asks_again_after_hours_and_sooner_after_a_failure() {
    let known = State::Known(Info::default());
    assert_eq!(next_check(&known, 100), 100 + EVERY);
    assert_eq!(
        next_check(&State::Failed(String::new(), None), 100),
        100 + RETRY
    );
    assert_eq!(next_check(&State::Limited(700), 100), 700);
}

#[test]
fn the_store_build_never_checks_for_or_installs_updates() {
    assert_eq!(enabled(), !cfg!(feature = "store") && !prerelease());
    if !enabled() {
        // None of these starts a request or a download, so the state stays unchecked.
        keep_checking(|| {});
        check(|| {});
        install(|| {});
        assert_eq!(read(), State::Unchecked);
        assert_eq!(last_check(), None);
    }
}

fn release(bytes: &[u8]) -> Info {
    Info {
        available: true,
        installable: true,
        size: bytes.len() as u64,
        digest: Some(format!("sha256:{}", sha256_hex(bytes))),
        ..Info::default()
    }
}

#[test]
fn an_installer_changed_after_its_download_is_not_run() {
    let folder = tempfile::tempdir().unwrap();
    let installer = keep(folder.path(), b"installer").unwrap();
    assert!(hold(&installer, &release(b"installer")).is_ok());
    std::fs::write(&installer, b"something").unwrap();
    assert!(hold(&installer, &release(b"installer")).is_err());
}

#[test]
fn each_download_gets_a_file_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let old = folder.path().join("vestra-update");
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("Vestra-setup.exe"), b"planted").unwrap();
    let mine = folder.path().join("vestra-update-notes");
    std::fs::create_dir(&mine).unwrap();
    let first = keep(folder.path(), b"installer").unwrap();
    assert_ne!(first, old.join("Vestra-setup.exe"));
    assert!(!old.exists());
    let second = keep(folder.path(), b"installer").unwrap();
    assert_ne!(first, second);
    assert_eq!(std::fs::read(&second).unwrap(), b"installer");
    assert!(mine.is_dir());
}

#[test]
fn only_the_first_press_starts_a_download() {
    let mut state = State::Known(release(b"installer"));
    assert!(claim(&mut state).is_some());
    assert!(matches!(state, State::Downloading(_)));
    assert!(claim(&mut state).is_none());
}

/// While the checked file is held it can be run, but not changed, replaced or deleted.
#[cfg(windows)]
#[test]
fn a_held_installer_runs_and_cannot_be_swapped() {
    let folder = tempfile::tempdir().unwrap();
    let program = std::fs::read(std::env::var("ComSpec").unwrap()).unwrap();
    let installer = keep(folder.path(), &program).unwrap();
    let held = hold(&installer, &release(&program)).unwrap();
    assert!(std::fs::write(&installer, b"swapped").is_err());
    assert!(std::fs::remove_file(&installer).is_err());
    assert!(std::fs::rename(&installer, installer.with_extension("old")).is_err());
    let ran = std::process::Command::new(&installer)
        .args(["/C", "exit 0"])
        .status()
        .unwrap();
    assert!(ran.success());
    drop(held);
    std::fs::remove_file(&installer).unwrap();
}

#[test]
fn prerelease_test_build_isolated_and_stable_channel_unchanged() {
    assert!(enabled_for("", false));
    assert!(!enabled_for("", true));
    assert!(!enabled_for("rc.1", false));
    assert!(!enabled_for("rc.1", true));
    assert!(!enabled_for("beta.2", false));
    assert_eq!(prerelease(), !env!("CARGO_PKG_VERSION_PRE").is_empty());
    if prerelease() {
        assert!(!enabled());
        // All public updater entry points return without invoking their callback or network.
        keep_checking(|| panic!("RC updater must not wake"));
        check(|| panic!("RC updater must not check"));
        install(|| panic!("RC updater must not install"));
        assert_eq!(read(), State::Unchecked);
        assert_eq!(last_check(), None);
    }
}
