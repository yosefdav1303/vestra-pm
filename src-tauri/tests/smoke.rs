//! Smoke test tingkat paket: memastikan versi di Cargo.toml, tauri.conf.json,
//! dan package.json selalu sama. Tanpa ini, nomor versi bisa melenceng diam-diam
//! karena ada tiga file yang menyebutnya.

use std::path::PathBuf;

#[test]
fn nomor_versi_konsisten_di_tiga_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("root workspace")
        .to_path_buf();

    let cargo_version = env!("CARGO_PKG_VERSION").to_string();

    let tauri_conf = std::fs::read_to_string(root.join("src-tauri/tauri.conf.json"))
        .expect("baca tauri.conf.json");
    let tauri_version = tauri_conf
        .split("\"version\":")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .expect("versi di tauri.conf.json");

    let package_json =
        std::fs::read_to_string(root.join("package.json")).expect("baca package.json");
    let package_version = package_json
        .split("\"version\":")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .expect("versi di package.json");

    assert_eq!(tauri_version, cargo_version, "tauri.conf.json beda versi");
    assert_eq!(package_version, cargo_version, "package.json beda versi");
}

#[allow(clippy::assertions_on_constants)]
#[test]
fn skema_database_tersedia_sebagai_konstanta_publik() {
    // Renderer meng,andalkan skema ini lewat bootstrap_workspace.
    assert!(vestra_lib::SCHEMA_VERSION >= 1);
}
