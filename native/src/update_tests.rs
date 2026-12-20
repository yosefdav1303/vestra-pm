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
