//! Integration test untuk command backend Vestra.
//!
//! Test ini membangun app Tauri sungguhan (runtime mock), lalu memanggil
//! command lewat jalur IPC yang sama dengan aplikasi. Jadi yang diuji adalah
//! SQL, aturan bisnis, dan serialisasi payload yang benar-benar dipakai
//! pengguna — bukan tiruan.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

use super::*;

static ENV_LOCK: Mutex<()> = Mutex::new(());

type MockApp = App<tauri::test::MockRuntime>;
type MockWindow = WebviewWindow<tauri::test::MockRuntime>;

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new() -> Self {
        let unique = format!(
            "vestra-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or_default()
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("temp workspace");
        Self { path }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct Harness {
    app: MockApp,
    window: MockWindow,
    _guard: MutexGuard<'static, ()>,
    _dir: TempWorkspace,
    root: PathBuf,
}

impl Harness {
    fn new() -> Self {
        // Env var itu global, jadi test diserialisasi agar tidak saling menimpa.
        let guard = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());

        let dir = TempWorkspace::new();
        let root = dir.path.join("workspace");
        fs::create_dir_all(&root).expect("workspace root");
        std::env::set_var("VESTRA_WORKSPACE_ROOT", &root);

        let app = app_builder(mock_builder())
            .build(mock_context(noop_assets()))
            .expect("mock tauri app");
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("mock webview");

        Self {
            app,
            window,
            _guard: guard,
            _dir: dir,
            root,
        }
    }

    fn call(&self, command: &str, args: Value) -> Result<Value, Value> {
        let request = InvokeRequest {
            cmd: command.to_string(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            // Origin lokal berbeda per platform; origin lain dianggap remote dan ditolak ACL.
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };

        tauri::test::get_ipc_response(&self.window, request).map(|body| match body {
            tauri::ipc::InvokeResponseBody::Json(text) => {
                serde_json::from_str(&text).unwrap_or(Value::String(text.clone()))
            }
            tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                Value::String(String::from_utf8_lossy(&bytes).to_string())
            }
        })
    }

    fn ok(&self, command: &str, args: Value) -> Value {
        match self.call(command, args) {
            Ok(value) => value,
            Err(error) => panic!("perintah `{command}` seharusnya berhasil, tapi: {error}"),
        }
    }

    fn err(&self, command: &str, args: Value) -> Value {
        match self.call(command, args) {
            Ok(value) => panic!("perintah `{command}` seharusnya gagal, tapi berhasil: {value}"),
            Err(error) => error,
        }
    }
}

#[test]
fn bootstrap_membuat_workspace_dengan_skema_terbaru() {
    let harness = Harness::new();
    let status = harness.ok("bootstrap_workspace", json!({}));

    assert_eq!(status["schema_version"], SCHEMA_VERSION);
    assert!(status["root"].as_str().unwrap().contains("workspace"));
    assert!(status["database"]
        .as_str()
        .unwrap()
        .ends_with("workspace.db"));
    assert!(status["has_provider"].as_bool().unwrap() == false);

    let folders: Vec<&str> = status["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(folders.contains(&"Notes"));
    assert!(folders.contains(&"Files"));
    assert!(folders.contains(&"Exports"));

    assert!(Path::new(status["database"].as_str().unwrap()).exists());
}

#[test]
fn catatan_bisa_dibuat_diubah_dicari_dan_dihapus() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_note",
        json!({ "title": "Keputusan arsitektur", "folder": "Work", "tags": "tag", "body": "Renderer dipisah" }),
    );
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["folder"], "Work");

    let notes = harness.ok("list_notes", json!({}));
    assert_eq!(notes.as_array().unwrap().len(), 1);

    let updated = harness.ok(
        "update_note",
        json!({ "noteId": id, "title": "Keputusan v2", "folder": "Research", "tags": "tag,x", "body": "Isi baru" }),
    );
    assert_eq!(updated["title"], "Keputusan v2");
    assert_eq!(updated["folder"], "Research");

    let hits = harness.ok("search_workspace", json!({ "query": "Keputusan" }));
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["entity_type"], "note");
    assert_eq!(hits[0]["id"], id);

    // Pencarian juga menyentuh isi, bukan hanya judul.
    let body_hits = harness.ok("search_workspace", json!({ "query": "Isi baru" }));
    assert_eq!(body_hits.as_array().unwrap().len(), 1);

    // Kata yang sudah dihapus tidak boleh muncul lagi.
    let stale = harness.ok("search_workspace", json!({ "query": "arsitektur" }));
    assert!(stale.as_array().unwrap().is_empty());

    harness.ok("delete_note", json!({ "noteId": id }));
    assert!(harness
        .ok("list_notes", json!({}))
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn note_yang_diarsipkan_bisa_dikembalikan_ke_inbox() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_note",
        json!({ "title": "Catatan lama", "folder": "Work", "tags": "", "body": "isi" }),
    );
    let id = created["id"].as_i64().unwrap();

    let archived = harness.ok("archive_note", json!({ "noteId": id }));
    assert_eq!(archived["folder"], "Archive");

    let restored = harness.ok(
        "update_note",
        json!({ "noteId": id, "title": "Catatan lama", "folder": "Inbox", "tags": "", "body": "isi" }),
    );
    assert_eq!(restored["folder"], "Inbox");
}

#[test]
fn note_yang_dikonversi_menjadi_task_masuk_antrean_triage() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_note",
        json!({ "title": "Tindak lanjut", "folder": "Work", "tags": "", "body": "isi" }),
    );
    let id = created["id"].as_i64().unwrap();

    let task = harness.ok("convert_note_to_task", json!({ "noteId": id }));
    assert_eq!(task["title"], "Tindak lanjut");
    assert_eq!(task["status"], "backlog");
    assert_eq!(task["needs_triage"], true);
}

#[test]
fn transisi_status_mengikuti_aturan_backend() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_task",
        json!({ "title": "Kerjakan laporan", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["status"], "backlog");

    // Todo harus melewati In progress sebelum Review.
    let todo = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "todo" }),
    );
    assert_eq!(todo["status"], "todo");
    harness.err(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "review" }),
    );

    let in_progress = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "in_progress" }),
    );
    assert_eq!(in_progress["status"], "in_progress");

    let review = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "review" }),
    );
    assert_eq!(review["status"], "review");

    let done = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "done" }),
    );
    assert_eq!(done["status"], "done");

    // Done bisa dibuka lagi ke kolom aktif; completion metadata ikut bersih.
    let reopened_active = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "in_progress" }),
    );
    assert_eq!(reopened_active["status"], "in_progress");
    assert!(reopened_active["completed_at"].is_null());

    let reopened = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "todo" }),
    );
    assert_eq!(reopened["status"], "todo");

    let backlogged = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "backlog" }),
    );
    assert_eq!(backlogged["status"], "backlog");
}

#[test]
fn triage_menugaskan_project_dan_sprint_lalu_mengosongkan_antrean() {
    let harness = Harness::new();

    let project = harness.ok(
        "create_project",
        json!({ "name": "Vestra", "description": "Project inti" }),
    );
    let project_id = project["id"].as_i64().unwrap();

    let sprint = harness.ok(
        "create_sprint",
        json!({ "name": "Sprint 1", "goal": "Selesakan renderer", "projectId": project_id }),
    );
    let sprint_id = sprint["id"].as_i64().unwrap();

    let created = harness.ok(
        "create_task",
        json!({ "title": "Butuh konteks", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let task_id = created["id"].as_i64().unwrap();

    let triaged = harness.ok(
        "triage_task",
        json!({ "taskId": task_id, "projectId": project_id, "sprintId": sprint_id }),
    );
    assert_eq!(triaged["needs_triage"], false);
    assert_eq!(triaged["project_id"], project_id);
    assert_eq!(triaged["sprint_id"], sprint_id);

    assert_eq!(
        harness
            .ok("list_projects", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        harness
            .ok("list_sprints", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn task_yang_diarsipkan_bisa_direstore_kembali_menjadi_todo() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_task",
        json!({ "title": "Dibuang", "description": "", "priority": "low", "projectId": null, "sprintId": null }),
    );
    let id = created["id"].as_i64().unwrap();

    let archived = harness.ok("archive_task", json!({ "taskId": id }));
    assert_eq!(archived["status"], "cancelled");

    let restored = harness.ok("restore_task", json!({ "taskId": id }));
    assert_eq!(restored["status"], "todo");
    assert_eq!(restored["needs_triage"], true);
}

#[test]
fn dismiss_menyembunyikan_task_tanpa_mengubah_status() {
    let harness = Harness::new();

    let created = harness.ok(
        "create_task",
        json!({ "title": "Tidak relevan", "description": "", "priority": "low", "projectId": null, "sprintId": null }),
    );
    let id = created["id"].as_i64().unwrap();

    let dismissed = harness.ok("dismiss_task", json!({ "taskId": id }));
    assert_eq!(dismissed["needs_triage"], false);
    assert_eq!(dismissed["status"], "backlog");
}

#[test]
fn migrasi_v22_memindahkan_blocked_ke_in_progress() {
    let dir = std::env::temp_dir().join(format!("vestra-migrate-v22-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("workspace.db");
    {
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
             INSERT INTO schema_migrations VALUES (21, 1);
             CREATE TABLE tasks (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'todo', source_note_id INTEGER, updated_at INTEGER NOT NULL DEFAULT 1);
             INSERT INTO tasks(title, status) VALUES ('Tertahan', 'blocked'), ('Biasa', 'todo');",
        )
        .unwrap();
    }
    let connection = crate::open_database(&path).unwrap();
    let rows: Vec<(String, String)> = connection
        .prepare("SELECT title, status FROM tasks ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Tertahan".to_string(), "in_progress".to_string()),
            ("Biasa".to_string(), "todo".to_string()),
        ]
    );
    drop(connection);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_impor_bisa_dipreview_dan_dibuka() {
    let harness = Harness::new();

    let asset = harness.ok(
        "import_file_bytes",
        json!({ "name": "catatan.txt", "mimeType": "text/plain", "bytes": [105, 115, 105], "folder": "Files" }),
    );
    let id = asset["id"].as_i64().unwrap();
    assert_eq!(asset["name"], "catatan.txt");
    assert_eq!(asset["folder"], "Files");
    assert_eq!(asset["size_bytes"], 3);

    let preview = harness.ok("preview_file_asset", json!({ "fileId": id }));
    assert_eq!(preview["text"], "isi");
    assert_eq!(preview["truncated"], false);

    let path = harness.ok("open_file_asset", json!({ "fileId": id }));
    assert!(Path::new(path.as_str().unwrap()).exists());

    assert_eq!(
        harness
            .ok("list_file_assets", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn impor_file_lebih_dari_50_mb_ditolak() {
    let harness = Harness::new();

    let error = harness.err(
        "import_file_bytes",
        json!({ "name": "besar.bin", "mimeType": "application/octet-stream", "bytes": vec![0_u8; 50 * 1024 * 1024 + 1], "folder": "Files" }),
    );
    assert!(
        error.to_string().to_lowercase().contains("50"),
        "error harus menyebut batas 50 MB: {error}"
    );
}

#[test]
fn backup_bisa_diekspor_dipulihkan_tanpa_menimpa_workspace_aktif() {
    let harness = Harness::new();

    harness.ok(
        "create_note",
        json!({ "title": "Ada di backup", "folder": "Work", "tags": "", "body": "isi" }),
    );

    let backup_path = harness.ok("export_workspace_backup", json!({}));
    let backup_path = backup_path.as_str().unwrap();
    assert!(Path::new(backup_path).exists());

    let bytes = fs::read(backup_path).expect("baca backup");
    let restored = harness.ok("restore_workspace_backup", json!({ "bytes": bytes }));
    let restored = restored.as_str().unwrap();
    assert!(restored.contains("Restored-"));
    assert!(Path::new(restored).exists());

    // Workspace aktif harus tetap utuh.
    assert_eq!(
        harness
            .ok("list_notes", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn salinan_workspace_membawa_manifest_dan_tidak_menimpa_asli() {
    let harness = Harness::new();

    harness.ok(
        "import_file_bytes",
        json!({ "name": "dokumen.txt", "mimeType": "text/plain", "bytes": [104, 97, 108, 111], "folder": "Files" }),
    );
    let history = harness.root.join(".vestra/assistant-history.json");
    fs::create_dir_all(history.parent().unwrap()).expect("history dir");
    fs::write(&history, r#"{"chats":[],"archived":[],"activeId":0}"#).expect("history");

    let copy_path = harness.ok("export_workspace_copy", json!({}));
    let copy_path = copy_path.as_str().unwrap();
    assert!(Path::new(copy_path).join("manifest.json").exists());
    // Database salinan disimpan di `.vestra/`, sama seperti workspace asli.
    assert!(Path::new(copy_path).join(".vestra/workspace.db").exists());
    assert!(Path::new(copy_path).join("Files/dokumen.txt").exists());
    assert!(Path::new(copy_path)
        .join(".vestra/assistant-history.json")
        .exists());
}

#[test]
fn restore_portable_membawa_lampiran_dan_riwayat_assistant() {
    let harness = Harness::new();
    let source_root = harness.root.join("Workspace-copy");
    let source_db = source_root.join(".vestra/workspace.db");
    fs::create_dir_all(source_db.parent().unwrap()).expect("source db dir");
    let source_connection = rusqlite::Connection::open(&source_db).expect("source connection");
    source_connection
        .execute_batch(
            "CREATE TABLE file_assets (relative_path TEXT NOT NULL, availability TEXT NOT NULL);
             INSERT INTO file_assets VALUES ('Files/docs/lampiran.txt', 'available');
             INSERT INTO file_assets VALUES ('Exports/managed.txt', 'available');",
        )
        .expect("source file assets");
    drop(source_connection);
    fs::create_dir_all(source_root.join("Files/docs")).expect("source files");
    fs::write(source_root.join("Files/docs/lampiran.txt"), b"lampiran").expect("attachment");
    fs::write(
        source_root.join(".vestra/assistant-history.json"),
        br#"{"chats":[],"archived":[],"activeId":0}"#,
    )
    .expect("source history");
    fs::create_dir_all(source_root.join("Exports")).expect("exports");
    fs::write(source_root.join("Exports/managed.txt"), b"managed").expect("managed export");

    let restored = harness.root.join("Restored-copy");
    fs::create_dir_all(&restored).expect("restored");
    copy_portable_workspace_contents(&source_db, &restored).expect("copy portable");

    assert_eq!(
        fs::read(restored.join("Files/docs/lampiran.txt")).expect("restored attachment"),
        b"lampiran"
    );
    assert!(restored.join(".vestra/assistant-history.json").exists());
    assert_eq!(
        fs::read(restored.join("Exports/managed.txt")).expect("restored managed export"),
        b"managed"
    );
}

#[cfg(unix)]
#[test]
fn restore_portable_tidak_mengikuti_symlink_parent() {
    let harness = Harness::new();
    let source_root = harness.root.join("Workspace-copy");
    let source_db = source_root.join(".vestra/workspace.db");
    fs::create_dir_all(source_db.parent().unwrap()).expect("source db dir");
    let source_connection = rusqlite::Connection::open(&source_db).expect("source connection");
    source_connection
        .execute_batch(
            "CREATE TABLE file_assets (relative_path TEXT NOT NULL, availability TEXT NOT NULL);
             INSERT INTO file_assets VALUES ('Files/linkdir/secret.txt', 'available');",
        )
        .expect("source file assets");
    drop(source_connection);

    let outside = harness.root.join("outside");
    fs::create_dir_all(&outside).expect("outside dir");
    fs::write(outside.join("secret.txt"), b"secret").expect("outside secret");
    fs::create_dir_all(source_root.join("Files")).expect("files dir");
    std::os::unix::fs::symlink(&outside, source_root.join("Files/linkdir")).expect("symlink");

    let restored = harness.root.join("Restored-copy");
    fs::create_dir_all(&restored).expect("restored");
    copy_portable_workspace_contents(&source_db, &restored).expect("copy portable");

    assert!(!restored.join("Files/linkdir/secret.txt").exists());
}

#[test]
fn pemeriksaan_integritas_melaporkan_database_sehat() {
    let harness = Harness::new();

    let report = harness.ok("check_workspace_integrity", json!({}));
    assert_eq!(report.as_str().unwrap(), "ok");
}

#[test]
fn provider_disimpan_dan_terdeteksi_di_status_workspace() {
    let harness = Harness::new();

    assert!(harness.ok("get_provider_settings", json!({})).is_null());

    let saved = harness.ok(
        "save_provider_settings",
        json!({ "kind": "ollama", "name": "Ollama", "model": "llama3.1", "url": "http://localhost:11434" }),
    );
    assert_eq!(saved["kind"], "ollama");

    let status = harness.ok("bootstrap_workspace", json!({}));
    assert_eq!(status["has_provider"], true);
}

#[test]
fn register_file_asset_menyalin_file_ke_dalam_workspace() {
    let harness = Harness::new();

    let outside = harness.root.parent().unwrap().join("luar.txt");
    fs::write(&outside, b"x").expect("tulis file luar");

    let asset = harness.ok(
        "register_file_asset",
        json!({ "sourcePath": outside.to_string_lossy(), "folder": "Files" }),
    );
    assert_eq!(asset["name"], "luar.txt");

    let relative = asset["relative_path"].as_str().unwrap();
    assert!(relative.starts_with("Files/"));
    assert!(harness.root.join(relative).exists());
}

#[test]
fn note_yang_dihapus_masuk_sampah_dan_bisa_dipulihkan_utuh() {
    let harness = Harness::new();
    let created = harness.ok(
        "create_note",
        json!({ "title": "Catatan penting", "folder": "Work", "tags": "a", "body": "Isi yang tidak boleh hilang" }),
    );
    let id = created["id"].as_i64().unwrap();

    // Hapus permanen ditolak selama note belum di Sampah.
    harness.err("purge_note", json!({ "noteId": id }));

    harness.ok("delete_note", json!({ "noteId": id }));
    assert!(harness
        .ok("list_notes", json!({}))
        .as_array()
        .unwrap()
        .is_empty());
    assert!(harness
        .ok("search_workspace", json!({ "query": "penting" }))
        .as_array()
        .unwrap()
        .is_empty());

    let trashed = harness.ok("list_trashed_notes", json!({}));
    assert_eq!(trashed.as_array().unwrap().len(), 1);
    assert_eq!(trashed[0]["body"], "Isi yang tidak boleh hilang");

    let restored = harness.ok("restore_note", json!({ "noteId": id }));
    assert_eq!(restored["body"], "Isi yang tidak boleh hilang");
    assert!(restored["deleted_at"].is_null());
    assert_eq!(
        harness
            .ok("list_notes", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );

    harness.ok("delete_note", json!({ "noteId": id }));
    harness.ok("purge_note", json!({ "noteId": id }));
    assert!(harness
        .ok("list_trashed_notes", json!({}))
        .as_array()
        .unwrap()
        .is_empty());
}


#[test]
fn task_yang_dihapus_masuk_sampah_dan_retensi_tiga_hari_membersihkannya() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Task salah", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let id = task["id"].as_i64().unwrap();

    harness.err("purge_task", json!({ "taskId": id }));
    harness.ok("delete_task", json!({ "taskId": id }));
    assert!(harness
        .ok("search_workspace", json!({ "query": "Task salah" }))
        .as_array()
        .unwrap()
        .is_empty());
    assert!(harness
        .ok("list_tasks", json!({}))
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        harness
            .ok("list_trashed_tasks", json!({}))
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let restored = harness.ok("restore_task", json!({ "taskId": id }));
    assert_eq!(restored["status"], "backlog");
    assert!(restored["deleted_at"].is_null());
    harness.ok("delete_task", json!({ "taskId": id }));

    let done_task = harness.ok(
        "create_task",
        json!({ "title": "Task selesai", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let done_id = done_task["id"].as_i64().unwrap();
    let done = harness.ok(
        "set_task_status",
        json!({ "taskId": done_id, "nextStatus": "done" }),
    );
    let completed_at = done["completed_at"].as_i64().unwrap();
    harness.ok("delete_task", json!({ "taskId": done_id }));
    let restored_done = harness.ok("restore_task", json!({ "taskId": done_id }));
    assert_eq!(restored_done["status"], "done");
    assert_eq!(restored_done["completed_at"], completed_at);

    let connection = open_database(&database_path(&harness.root)).expect("database test");
    connection
        .execute(
            "UPDATE tasks SET deleted_at = ?1 WHERE id = ?2",
            params![now_unix() - 4 * 24 * 60 * 60, id],
        )
        .expect("mundurkan tanggal trash");
    purge_expired_trash(&connection).expect("retensi trash");
    assert!(harness
        .ok("list_trashed_tasks", json!({}))
        .as_array()
        .unwrap()
        .is_empty());

    let focus = harness.ok(
        "add_focus_session",
        json!({ "taskId": id, "startedAt": now_unix() + 60, "seconds": 60 }),
    );
    assert!(focus["task_id"].is_null());
}

#[test]
fn note_bisa_bersarang_difavoritkan_dan_menolak_siklus() {
    let harness = Harness::new();
    let parent = harness.ok(
        "create_note",
        json!({ "title": "Induk", "folder": "Work", "tags": "", "body": "a" }),
    );
    let parent_id = parent["id"].as_i64().unwrap();
    let child = harness.ok(
        "create_note",
        json!({ "title": "Anak", "folder": "Work", "tags": "", "body": "b", "parentId": parent_id }),
    );
    let child_id = child["id"].as_i64().unwrap();
    assert_eq!(child["parent_id"], parent_id);

    let starred = harness.ok(
        "set_note_meta",
        json!({ "noteId": child_id, "parentId": parent_id, "favorite": true }),
    );
    assert_eq!(starred["favorite"], true);
    assert_eq!(starred["body"], "b");

    harness.err(
        "set_note_meta",
        json!({ "noteId": parent_id, "parentId": child_id, "favorite": false }),
    );
    harness.err(
        "set_note_meta",
        json!({ "noteId": parent_id, "parentId": parent_id, "favorite": false }),
    );
}

#[test]
fn migrasi_v5_ke_v6_mempertahankan_semua_note() {
    let dir = std::env::temp_dir().join(format!("vestra-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("workspace.db");
    {
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
             INSERT INTO schema_migrations VALUES (5, 1);
             CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, folder TEXT NOT NULL DEFAULT 'Inbox', tags TEXT NOT NULL DEFAULT '', body TEXT NOT NULL, updated_at INTEGER NOT NULL);
             INSERT INTO notes(title, folder, tags, body, updated_at) VALUES ('Lama 1', 'Work', 'x', 'isi satu', 10), ('Lama 2', 'Archive', '', 'isi dua', 20);",
        )
        .unwrap();
    }
    let connection = crate::open_database(&path).unwrap();
    let rows: Vec<(String, String, String, Option<i64>, i64, Option<i64>)> = connection
        .prepare(
            "SELECT title, folder, body, parent_id, favorite, deleted_at FROM notes ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Lama 1".to_string(),
                "Work".to_string(),
                "isi satu".to_string(),
                None,
                0,
                None
            ),
            (
                "Lama 2".to_string(),
                "Archive".to_string(),
                "isi dua".to_string(),
                None,
                0,
                None
            ),
        ]
    );
    drop(connection);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sesi_fokus_tersimpan_dan_tanggal_sprint_bisa_diatur() {
    let harness = Harness::new();
    harness.ok(
        "add_focus_session",
        json!({ "taskId": null, "startedAt": 1_700_000_000, "seconds": 1500 }),
    );
    harness.err(
        "add_focus_session",
        json!({ "taskId": null, "startedAt": 1_700_000_000, "seconds": 0 }),
    );
    // Sesi yang sama dari jendela kedua tidak dicatat dua kali.
    harness.ok(
        "add_focus_session",
        json!({ "taskId": null, "startedAt": 1_700_000_000, "seconds": 1500 }),
    );
    let sessions = harness.ok("list_focus_sessions", json!({}));
    assert_eq!(sessions.as_array().unwrap().len(), 1);
    assert_eq!(sessions[0]["seconds"], 1500);

    let sprint = harness.ok(
        "create_sprint",
        json!({ "name": "Sprint 1", "goal": "", "projectId": null }),
    );
    let id = sprint["id"].as_i64().unwrap();
    let dated = harness.ok(
        "set_sprint_dates",
        json!({ "sprintId": id, "startsAt": 100, "endsAt": 200 }),
    );
    assert_eq!(dated["starts_at"], 100);
    harness.err(
        "set_sprint_dates",
        json!({ "sprintId": id, "startsAt": 200, "endsAt": 100 }),
    );
}

#[test]
fn canvas_terpisah_per_canvas_dan_item_lama_tetap_di_canvas_utama() {
    let app = Harness::new();
    app.ok("bootstrap_workspace", json!({}));
    let item = |canvas_id: Value, text: &str| {
        json!({ "kind": "sticky", "x": 0.0, "y": 0.0, "w": 160.0, "h": 110.0,
                "text": text, "color": "amber", "fromId": null, "toId": null, "canvasId": canvas_id })
    };
    // Tanpa canvasId (pemanggil lama) item masuk canvas utama.
    app.ok("create_canvas_item", item(Value::Null, "utama"));
    let second = app.ok("create_canvas", json!({ "name": "  Alur checkout " }));
    assert_eq!(second["name"], "Alur checkout");
    app.ok("create_canvas_item", item(second["id"].clone(), "kedua"));

    let main_items = app.ok("list_canvas_items", json!({ "canvasId": 1 }));
    assert_eq!(main_items.as_array().unwrap().len(), 1);
    assert_eq!(main_items[0]["text"], "utama");
    let second_items = app.ok("list_canvas_items", json!({ "canvasId": second["id"] }));
    assert_eq!(second_items[0]["text"], "kedua");

    app.ok(
        "rename_canvas",
        json!({ "canvasId": second["id"], "name": "Flow" }),
    );
    let canvases = app.ok("list_canvases", json!({}));
    assert_eq!(canvases.as_array().unwrap().len(), 2);
    assert_eq!(canvases[1]["name"], "Flow");
    assert_eq!(canvases[1]["items"], 1);

    app.err("delete_canvas", json!({ "canvasId": 1 }));
    app.err("create_canvas", json!({ "name": "   " }));
    app.ok("delete_canvas", json!({ "canvasId": second["id"] }));
    assert_eq!(
        app.ok("list_canvases", json!({})).as_array().unwrap().len(),
        1
    );
    // Menghapus canvas kedua tidak menyentuh canvas utama.
    assert_eq!(
        app.ok("list_canvas_items", json!({ "canvasId": 1 }))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn pindah_workspace_menyalin_semua_note_dan_tidak_menyentuh_folder_asal() {
    let app = Harness::new();
    app.ok("bootstrap_workspace", json!({}));
    app.ok(
        "create_note",
        json!({ "title": "Catatan penting", "folder": "Work", "tags": "tag", "body": "isi yang tidak boleh hilang" }),
    );
    let source = PathBuf::from(std::env::var("VESTRA_WORKSPACE_ROOT").unwrap());
    fs::write(source.join("Files").join("lampiran.txt"), "lampiran").unwrap();
    let outside = TempWorkspace::new();

    // Folder tujuan yang berisi file lain: workspace masuk ke subfolder Vestra.
    fs::write(outside.path.join("foto.jpg"), "bukan milik Vestra").unwrap();
    let (root, adopted) = relocate_workspace(&source, &outside.path).unwrap();
    assert_eq!(root, outside.path.join("Vestra"));
    assert!(!adopted);
    let moved = open_database(&database_path(&root)).unwrap();
    let body: String = moved
        .query_row(
            "SELECT body FROM notes WHERE title = 'Catatan penting'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(body, "isi yang tidak boleh hilang");
    assert_eq!(
        fs::read_to_string(root.join("Files").join("lampiran.txt")).unwrap(),
        "lampiran"
    );
    assert_eq!(
        fs::read_to_string(outside.path.join("foto.jpg")).unwrap(),
        "bukan milik Vestra"
    );

    // Folder asal tetap utuh.
    let notes = app.ok("list_notes", json!({}));
    assert_eq!(notes.as_array().unwrap().len(), 1);

    // Tujuan yang sudah berisi workspace dipakai apa adanya, tidak ditimpa.
    let (again, adopted) = relocate_workspace(&source, &outside.path).unwrap();
    assert_eq!(again, root);
    assert!(adopted);

    assert!(relocate_workspace(&source, &source).is_err());
    assert!(relocate_workspace(&source, &source.join("Files").join("dalam")).is_err());
    assert!(!source.join("Files").join("dalam").exists());
    // Files berisi lampiran.txt, jadi tujuannya Files/Vestra: tetap ditolak tanpa jejak.
    assert!(relocate_workspace(&source, &source.join("Files")).is_err());
    assert!(!source.join("Files").join("Vestra").exists());
    assert!(relocate_workspace(&source, Path::new("relatif")).is_err());
    // Lokasi dikunci env di harness tes, jadi command menolak.
    app.err(
        "move_workspace",
        json!({ "target": outside.path.display().to_string() }),
    );
}

#[test]
fn snapshot_otomatis_terdaftar_dan_bisa_direstore_aman() {
    let harness = Harness::new();
    harness.ok(
        "create_note",
        json!({ "title": "Snapshot note", "folder": "Work", "tags": "", "body": "isi snapshot" }),
    );

    let first_tick = harness.ok("tick_workspace_auto_backup", json!({}));
    assert_eq!(first_tick, json!(true));
    let second_tick = harness.ok("tick_workspace_auto_backup", json!({}));
    assert_eq!(second_tick, json!(false));

    let status = harness.ok("backup_safety_status", json!({}));
    assert_eq!(status["enabled"], json!(true));
    assert!(status["snapshot_count"].as_i64().unwrap() >= 1);
    assert_eq!(status["integrity"], json!("ok"));

    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    let first = snapshots.as_array().unwrap().first().unwrap();
    assert_eq!(first["note_count"].as_i64().unwrap(), 1);
    let restored = harness.ok(
        "restore_workspace_snapshot",
        json!({ "path": first["path"].as_str().unwrap() }),
    );
    let restored = restored.as_str().unwrap();
    assert!(restored.contains("Restored-"));
    assert!(Path::new(restored).exists());

    let off = harness.ok("set_auto_backup_enabled", json!({ "enabled": false }));
    assert_eq!(off["enabled"], json!(false));
}

#[test]
fn ekspor_json_dan_markdown_zip_dibuat_di_folder_exports() {
    let harness = Harness::new();
    harness.ok(
        "create_note",
        json!({ "title": "Export me", "folder": "Work", "tags": "tag", "body": "# Isi\n\nteks" }),
    );
    harness.ok(
        "create_task",
        json!({ "title": "Export task", "description": "", "priority": "high", "projectId": null, "sprintId": null }),
    );

    let json_path = harness.ok("export_workspace_json", json!({}));
    let json_path = json_path.as_str().unwrap();
    let exported: Value = serde_json::from_str(&fs::read_to_string(json_path).unwrap()).unwrap();
    assert_eq!(exported["format"], json!("vestra-workspace-json-v1"));
    assert_eq!(exported["notes"].as_array().unwrap().len(), 1);
    assert_eq!(exported["tasks"].as_array().unwrap().len(), 1);

    let zip_path = harness.ok("export_notes_markdown_zip", json!({}));
    let zip_path = zip_path.as_str().unwrap();
    assert!(zip_path.ends_with(".zip"));
    let archive = fs::File::open(zip_path).unwrap();
    let mut zip = zip::ZipArchive::new(archive).unwrap();
    assert_eq!(zip.len(), 1);
    let mut content = String::new();
    use std::io::Read;
    zip.by_index(0)
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert!(content.contains("Export me"));
    assert!(content.contains("# Isi"));
}

#[test]
fn subtask_hanya_satu_level_dan_mewarisi_project() {
    let harness = Harness::new();
    let project = harness.ok(
        "create_project",
        json!({ "name": "Engine", "description": "" }),
    );
    let parent = harness.ok(
        "create_task",
        json!({ "title": "Parent", "description": "", "priority": "high", "projectId": project["id"], "sprintId": null }),
    );
    // Komentar manual membuat id di task_comments berbeda dari id task baru;
    // create_subtask tetap harus mengembalikan task yang baru dibuat.
    harness.ok(
        "add_task_comment",
        json!({ "taskId": parent["id"], "body": "progress" }),
    );
    let child = harness.ok(
        "create_subtask",
        json!({ "parentId": parent["id"], "title": "Child" }),
    );
    assert_eq!(child["title"], json!("Child"));
    assert_eq!(child["parent_id"], parent["id"]);
    assert_eq!(child["project_id"], project["id"]);
    assert_eq!(child["priority"], json!("high"));

    let error = harness.err(
        "create_subtask",
        json!({ "parentId": child["id"], "title": "Too deep" }),
    );
    assert!(error.to_string().contains("one level"));
}

#[test]
fn dependency_divalidasi_dan_siklus_ditolak() {
    let harness = Harness::new();
    let first = harness.ok(
        "create_task",
        json!({ "title": "First", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let second = harness.ok(
        "create_task",
        json!({ "title": "Second", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );

    let updated = harness.ok(
        "set_task_dependencies",
        json!({ "taskId": second["id"], "dependsOn": [first["id"]] }),
    );
    assert_eq!(
        updated["depends_on"],
        json!(first["id"].as_i64().unwrap().to_string())
    );

    let error = harness.err(
        "set_task_dependencies",
        json!({ "taskId": first["id"], "dependsOn": [second["id"]] }),
    );
    assert!(error.to_string().contains("cycle"));

    let error = harness.err(
        "set_task_dependencies",
        json!({ "taskId": first["id"], "dependsOn": [first["id"]] }),
    );
    assert!(error.to_string().contains("itself"));
}

#[test]
fn recurring_task_membuat_instance_berikutnya_saat_done() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Water plants", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "daily" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let clone = tasks
        .iter()
        .find(|item| item["id"] != task["id"])
        .expect("recurring clone");
    assert_eq!(clone["title"], json!("Water plants"));
    assert_eq!(clone["status"], json!("todo"));
    assert_eq!(clone["recurrence"], json!("daily"));
    assert!(clone["due_date"].as_i64().unwrap() > 0);
}

#[test]
fn custom_fields_harus_json_object_dan_restore_state_bisa_undo_bulk() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Custom", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let error = harness.err(
        "set_task_custom_fields",
        json!({ "taskId": task["id"], "customFields": "[]" }),
    );
    assert!(error.to_string().contains("JSON object"));

    let updated = harness.ok(
        "set_task_custom_fields",
        json!({ "taskId": task["id"], "customFields": "{\"client\":\"Acme\"}" }),
    );
    assert!(updated["custom_fields"].as_str().unwrap().contains("Acme"));

    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    let restored = harness.ok(
        "restore_task_state",
        json!({ "taskId": task["id"], "status": "in_progress", "completedAt": null }),
    );
    assert_eq!(restored["status"], json!("in_progress"));
    assert_eq!(restored["completed_at"], Value::Null);
}

#[test]
fn note_versions_menyimpan_snapshot_dan_restore_bisa_diundo() {
    let harness = Harness::new();
    let note = harness.ok(
        "create_note",
        json!({ "title": "Versioned", "folder": "Work", "tags": "", "body": "v1", "parentId": null, "projectId": null }),
    );
    harness.ok(
        "update_note",
        json!({ "noteId": note["id"], "title": "Versioned", "folder": "Work", "tags": "", "body": "v2" }),
    );
    harness.ok(
        "update_note",
        json!({ "noteId": note["id"], "title": "Versioned", "folder": "Work", "tags": "", "body": "v3" }),
    );

    let versions = harness.ok("list_note_versions", json!({ "noteId": note["id"] }));
    let versions = versions.as_array().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0]["preview"], json!("v1"));

    let restored = harness.ok(
        "restore_note_version",
        json!({ "noteId": note["id"], "versionId": versions[0]["id"] }),
    );
    assert_eq!(restored["body"], json!("v1"));

    let versions_after = harness.ok("list_note_versions", json!({ "noteId": note["id"] }));
    assert_eq!(versions_after.as_array().unwrap().len(), 2);
    assert!(versions_after
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["preview"] == json!("v3")));
}

#[test]
fn undo_completion_recurring_menarik_clone_yang_belum_diedit() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Recurring undo", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "daily" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    harness.ok(
        "restore_task_state",
        json!({ "taskId": task["id"], "status": "todo", "completedAt": null }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    let original = tasks.iter().find(|item| item["id"] == task["id"]).unwrap();
    let clone = tasks.iter().find(|item| item["id"] != task["id"]).unwrap();
    assert_eq!(original["status"], json!("todo"));
    assert_eq!(clone["status"], json!("cancelled"));
}

#[test]
fn snapshot_membawa_attachment_dan_restore_mengembalikan_filenya() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "lampiran.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files" }),
    );
    let snapshot = harness.ok("backup_workspace_now", json!({}));
    let snapshot = snapshot.as_str().unwrap();
    let snapshot_path = Path::new(snapshot);
    let companion = snapshot_path.with_file_name(format!(
        "{}-files",
        snapshot_path.file_stem().unwrap().to_str().unwrap()
    ));
    assert!(companion.join("Files/lampiran.txt").exists());

    let restored = harness.ok("restore_workspace_snapshot", json!({ "path": snapshot }));
    let restored = restored.as_str().unwrap();
    assert_eq!(
        fs::read(Path::new(restored).join("Files/lampiran.txt")).unwrap(),
        vec![104, 105]
    );
}

#[test]
fn snapshot_recovery_tetap_terlihat_saat_database_aktif_rusak() {
    let harness = Harness::new();
    harness.ok("backup_workspace_now", json!({}));
    fs::write(harness.root.join(".vestra/workspace.db"), b"corrupt").unwrap();

    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    assert!(!snapshots.as_array().unwrap().is_empty());
    let status = harness.ok("backup_safety_status", json!({}));
    assert!(status["snapshot_count"].as_i64().unwrap() >= 1);
}

#[test]
fn auto_backup_idle_tidak_membuat_snapshot_identik() {
    let harness = Harness::new();
    harness.ok(
        "create_note",
        json!({ "title": "Idle", "folder": "Work", "tags": "", "body": "v1", "parentId": null, "projectId": null }),
    );
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );

    let backup_dir = harness.root.join(".vestra/backups");
    let snapshot = fs::read_dir(&backup_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|value| value.to_str()) == Some("db"))
        .unwrap();
    let old_snapshot = backup_dir.join("snapshot-1.db");
    fs::rename(&snapshot, &old_snapshot).unwrap();

    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(false)
    );
    let count = fs::read_dir(&backup_dir)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .path()
                .extension()
                .and_then(|value| value.to_str())
                == Some("db")
        })
        .count();
    assert_eq!(count, 1);

    let note = harness.ok("list_notes", json!({}));
    let note_id = note.as_array().unwrap()[0]["id"].as_i64().unwrap();
    harness.ok(
        "update_note",
        json!({ "noteId": note_id, "title": "Idle", "folder": "Work", "tags": "", "body": "v2" }),
    );
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
}

#[test]
fn recurring_undo_hanya_membatalkan_clone_milik_completion_itu() {
    let harness = Harness::new();
    let first = harness.ok(
        "create_task",
        json!({ "title": "Same series", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let second = harness.ok(
        "create_task",
        json!({ "title": "Same series", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    for task in [&first, &second] {
        harness.ok(
            "set_task_recurrence",
            json!({ "taskId": task["id"], "recurrence": "daily" }),
        );
        harness.ok(
            "set_task_status",
            json!({ "taskId": task["id"], "nextStatus": "done" }),
        );
    }
    harness.ok(
        "restore_task_state",
        json!({ "taskId": first["id"], "status": "todo", "completedAt": null }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    let first_clone = tasks
        .iter()
        .find(|item| item["recurring_parent_id"] == first["id"])
        .expect("first clone");
    let second_clone = tasks
        .iter()
        .find(|item| item["recurring_parent_id"] == second["id"])
        .expect("second clone");
    assert_eq!(first_clone["status"], json!("cancelled"));
    assert_eq!(second_clone["status"], json!("todo"));
}

#[test]
fn reopen_recurring_tidak_membuat_duplicate_occurrence_aktif() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "No duplicate recurrence", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "daily" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "todo" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    assert_eq!(tasks.as_array().unwrap().len(), 2);
}

#[test]
fn recurring_weekdays_melompati_akhir_pekan() {
    let harness = Harness::new();
    let friday = 86_400;
    let task = harness.ok(
        "create_task",
        json!({ "title": "Weekday series", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "update_task",
        json!({ "taskId": task["id"], "title": "Weekday series", "description": "", "priority": "medium", "owner": "", "estimate": "", "requirement": "", "projectId": null, "sprintId": null, "dueDate": friday, "startDate": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "weekdays" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let clone = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] != task["id"])
        .unwrap();
    assert_eq!(clone["due_date"], json!(4 * 86_400));
}

#[test]
fn recurring_monthly_mempertahankan_tanggal_dengan_clamp() {
    let harness = Harness::new();
    let jan_31_1970 = 30 * 86_400;
    let feb_28_1970 = 58 * 86_400;
    let task = harness.ok(
        "create_task",
        json!({ "title": "Monthly series", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "update_task",
        json!({ "taskId": task["id"], "title": "Monthly series", "description": "", "priority": "medium", "owner": "", "estimate": "", "requirement": "", "projectId": null, "sprintId": null, "dueDate": jan_31_1970, "startDate": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "monthly" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let clone = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] != task["id"])
        .unwrap();
    assert_eq!(clone["due_date"], json!(feb_28_1970));

    harness.ok(
        "set_task_status",
        json!({ "taskId": clone["id"], "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    assert_eq!(tasks.len(), 3);
    let grandchild = tasks
        .iter()
        .find(|item| item["recurring_parent_id"] == clone["id"])
        .unwrap();
    let march_31_1970 = 89 * 86_400;
    assert_eq!(grandchild["due_date"], json!(march_31_1970));
}

#[test]
fn recurring_weekdays_memakai_kalender_lokal_bukan_utc() {
    std::env::set_var("TZ", "Asia/Jakarta");
    let harness = Harness::new();
    // Jumat 1970-01-02 00:00 WIB = Kamis 17:00 UTC. Implementasi UTC-native
    // salah membaca ini sebagai Kamis dan menghasilkan Sabtu lokal.
    let friday_local_midnight = 61_200;
    let monday_local_midnight = 320_400;
    let task = harness.ok(
        "create_task",
        json!({ "title": "Local weekday", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "update_task",
        json!({ "taskId": task["id"], "title": "Local weekday", "description": "", "priority": "medium", "owner": "", "estimate": "", "requirement": "", "projectId": null, "sprintId": null, "dueDate": friday_local_midnight, "startDate": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "weekdays" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let clone = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] != task["id"])
        .unwrap();
    assert_eq!(clone["due_date"], json!(monday_local_midnight));
    drop(harness);
    std::env::set_var("TZ", "UTC");
}

#[test]
fn backup_tetap_berhasil_saat_attachment_hilang_dan_menandainya() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "hilang.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    fs::remove_file(harness.root.join("Files/hilang.txt")).unwrap();

    let snapshot = harness.ok("backup_workspace_now", json!({}));
    assert!(Path::new(snapshot.as_str().unwrap()).exists());
    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    let first = &snapshots.as_array().unwrap()[0];
    assert_eq!(first["missing_attachments"], json!(1));
    assert_eq!(first["copied_attachments"], json!(0));
}

#[test]
fn edit_attachment_memicu_auto_backup_meski_database_tidak_berubah() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "edit.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );

    let backup_dir = harness.root.join(".vestra/backups");
    let snapshot = fs::read_dir(&backup_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|value| value.to_str()) == Some("db"))
        .unwrap();
    fs::rename(&snapshot, backup_dir.join("snapshot-1.db")).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(harness.root.join("Files/edit.txt"))
        .unwrap()
        .write_all(b"!")
        .unwrap();

    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
}

#[test]
fn snapshot_yang_dihapus_memaksa_auto_backup_baru() {
    let harness = Harness::new();
    harness.ok(
        "create_note",
        json!({ "title": "Restore", "folder": "Work", "tags": "", "body": "v1", "parentId": null, "projectId": null }),
    );
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
    let backup_dir = harness.root.join(".vestra/backups");
    for entry in fs::read_dir(&backup_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|value| value.to_str()) == Some("db") {
            fs::remove_file(path).unwrap();
        }
    }

    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
}

#[test]
fn snapshot_incomplete_berextension_tmp_tidak_terlihat() {
    let harness = Harness::new();
    let snapshot = harness.ok("backup_workspace_now", json!({}));
    let snapshot = snapshot.as_str().unwrap();
    let backup_dir = harness.root.join(".vestra/backups");
    fs::copy(snapshot, backup_dir.join("unfinished.tmp")).unwrap();

    let before = harness.ok("list_workspace_snapshots", json!({}));
    let count = before
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["name"].as_str().unwrap().ends_with(".tmp"))
        .count();
    assert_eq!(count, 0);
}

#[cfg(unix)]
#[test]
fn attachment_copy_error_tidak_menandai_workspace_sudah_aman() {
    use std::os::unix::fs::PermissionsExt;

    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "locked.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    let file = harness.root.join("Files/locked.txt");
    fs::set_permissions(&file, fs::Permissions::from_mode(0)).unwrap();

    let snapshot = harness.ok("backup_workspace_now", json!({}));
    assert!(Path::new(snapshot.as_str().unwrap()).exists());
    assert!(harness.root.join(".vestra/backups/content.sha256").exists());
    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    assert_eq!(
        snapshots.as_array().unwrap()[0]["error_attachments"],
        json!(1)
    );

    let backup_dir = harness.root.join(".vestra/backups");
    fs::rename(snapshot.as_str().unwrap(), backup_dir.join("snapshot-1.db")).unwrap();
    // Selama file tetap unreadable, fingerprint sama dan backup incomplete
    // tidak digandakan terus-menerus.
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(false)
    );

    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
    assert!(harness.root.join(".vestra/backups/content.sha256").exists());
}

#[test]
fn snapshot_incomplete_tidak_menggusur_restore_point_lengkap() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "retention.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    let complete = harness.ok("backup_workspace_now", json!({}));
    let complete = complete.as_str().unwrap().to_string();
    fs::remove_file(harness.root.join("Files/retention.txt")).unwrap();
    let incomplete = harness.ok("backup_workspace_now", json!({}));
    let incomplete = incomplete.as_str().unwrap().to_string();

    let backup_dir = harness.root.join(".vestra/backups");
    let base = now_unix() + 10_000;
    for index in 0..45 {
        let stamp = base + index;
        let target = backup_dir.join(format!("snapshot-{stamp}.db"));
        fs::copy(&incomplete, &target).unwrap();
        fs::write(
            backup_dir.join(format!("snapshot-{stamp}-files.json")),
            r#"{"copied":[],"missing":[],"errors":[{"path":"Files/retention.txt","error":"locked"}]}"#,
        )
        .unwrap();
    }

    harness.ok("backup_workspace_now", json!({}));
    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    let snapshots = snapshots.as_array().unwrap();
    assert!(snapshots
        .iter()
        .any(|snapshot| snapshot["missing_attachments"] == json!(0)));
    assert!(snapshots
        .iter()
        .any(|snapshot| snapshot["path"] == json!(complete)));
}

#[test]
fn mengubah_due_date_menggeser_anchor_recurring_monthly() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Move monthly", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    harness.ok(
        "set_task_recurrence",
        json!({ "taskId": task["id"], "recurrence": "monthly" }),
    );
    let dec_15_1970 = 348 * 86_400;
    let jan_15_1971 = 379 * 86_400;
    harness.ok(
        "update_task",
        json!({ "taskId": task["id"], "title": "Move monthly", "description": "", "priority": "medium", "owner": "", "estimate": "", "requirement": "", "projectId": null, "sprintId": null, "dueDate": dec_15_1970, "startDate": null }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let clone = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] != task["id"])
        .unwrap();
    assert_eq!(clone["due_date"], json!(jan_15_1971));
}

#[test]
fn copy_error_aksi_backup_diretry_setelah_jeda_dan_tujuan_sehat() {
    let harness = Harness::new();
    harness.ok(
        "create_note",
        json!({ "title": "Retry destination", "folder": "Work", "tags": "", "body": "v1", "parentId": null, "projectId": null }),
    );
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
    let backup_dir = harness.root.join(".vestra/backups");
    let snapshot = fs::read_dir(&backup_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|value| value.to_str()) == Some("db"))
        .unwrap();

    let recent_stamp = now_unix() - 16 * 60;
    let recent = backup_dir.join(format!("snapshot-{recent_stamp}.db"));
    fs::rename(&snapshot, &recent).unwrap();
    let recent_manifest = backup_dir.join(format!("snapshot-{recent_stamp}-files.json"));
    fs::write(
        &recent_manifest,
        r#"{"copied":[],"missing":[],"errors":[{"path":"Files/x","error":"destination full"}]}"#,
    )
    .unwrap();
    // Error baru saja terjadi: jangan langsung membuat duplikat incomplete.
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(false)
    );

    let old_stamp = now_unix() - 2 * 60 * 60;
    let old = backup_dir.join(format!("snapshot-{old_stamp}.db"));
    fs::rename(&recent, &old).unwrap();
    fs::rename(
        &recent_manifest,
        backup_dir.join(format!("snapshot-{old_stamp}-files.json")),
    )
    .unwrap();
    // Setelah cukup lama dan tujuan menulis sehat, retry dilakukan walau
    // konten workspace tidak berubah.
    assert_eq!(
        harness.ok("tick_workspace_auto_backup", json!({})),
        json!(true)
    );
}

#[test]
fn snapshot_terakhir_dengan_attachment_unik_tidak_dipruning() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "unique.txt", "mimeType": "text/plain", "bytes": [104, 105], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    let complete = harness.ok("backup_workspace_now", json!({}));
    let complete = complete.as_str().unwrap().to_string();
    fs::remove_file(harness.root.join("Files/unique.txt")).unwrap();
    let missing = harness.ok("backup_workspace_now", json!({}));
    let missing = missing.as_str().unwrap().to_string();

    let backup_dir = harness.root.join(".vestra/backups");
    let base = now_unix() + 20_000;
    for index in 0..45 {
        let stamp = base + index;
        fs::copy(&missing, backup_dir.join(format!("snapshot-{stamp}.db"))).unwrap();
        fs::write(
            backup_dir.join(format!("snapshot-{stamp}-files.json")),
            r#"{"copied":[],"missing":[{"path":"Files/unique.txt","error":"file is missing"}],"errors":[]}"#,
        )
        .unwrap();
    }

    harness.ok("backup_workspace_now", json!({}));
    assert!(Path::new(&complete).exists());
    let snapshots = harness.ok("list_workspace_snapshots", json!({}));
    assert!(snapshots
        .as_array()
        .unwrap()
        .iter()
        .any(|snapshot| snapshot["path"] == json!(complete)));
}

#[test]
fn attachment_lama_tetap_disimpan_saat_path_dipakai_ulang() {
    let harness = Harness::new();
    harness.ok(
        "import_file_bytes",
        json!({ "name": "reused.txt", "mimeType": "text/plain", "bytes": [111, 108, 100], "folder": "Files", "projectId": null, "sprintId": null }),
    );
    let original = harness.ok("backup_workspace_now", json!({}));
    let original = original.as_str().unwrap().to_string();
    fs::write(harness.root.join("Files/reused.txt"), b"new").unwrap();
    let replacement = harness.ok("backup_workspace_now", json!({}));
    let replacement = replacement.as_str().unwrap().to_string();

    let backup_dir = harness.root.join(".vestra/backups");
    let base = now_unix() + 30_000;
    for index in 0..45 {
        let stamp = base + index;
        fs::copy(
            &replacement,
            backup_dir.join(format!("snapshot-{stamp}.db")),
        )
        .unwrap();
        fs::copy(
            backup_dir.join(format!(
                "{}-files.json",
                Path::new(&replacement)
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
            )),
            backup_dir.join(format!("snapshot-{stamp}-files.json")),
        )
        .unwrap();
    }

    harness.ok("backup_workspace_now", json!({}));
    assert!(Path::new(&original).exists());
}

#[test]
fn komentar_task_manual_dan_aktivitas_status_berurutan() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Track progress", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let comment = harness.ok(
        "add_task_comment",
        json!({ "taskId": task["id"], "body": "Sedang mengerjakan API" }),
    );
    assert_eq!(comment["kind"], json!("comment"));
    assert!(comment["created_at"].as_i64().unwrap() > 0);

    harness.ok(
        "set_task_status",
        json!({ "taskId": task["id"], "nextStatus": "in_progress" }),
    );
    let comments = harness.ok("list_task_comments", json!({ "taskId": task["id"] }));
    let items = comments.as_array().unwrap();
    assert!(items
        .iter()
        .any(|item| item["body"] == json!("Task created")));
    assert!(items
        .iter()
        .any(|item| item["body"] == json!("Sedang mengerjakan API")));
    assert!(items.iter().any(|item| item["body"]
        .as_str()
        .unwrap()
        .contains("Status changed from backlog to in_progress")));

    let error = harness.err(
        "add_task_comment",
        json!({ "taskId": task["id"], "body": "   " }),
    );
    assert!(error.to_string().contains("needs text"));
}

#[test]
fn capture_task_atomic_membawa_due_dan_recurrence() {
    let harness = Harness::new();
    let due = 1_800_000_000i64;
    let task = harness.ok(
        "create_capture_task",
        json!({ "title": "Capture atomic", "priority": "high", "dueDate": due, "recurrence": "weekly" }),
    );
    assert_eq!(task["title"], json!("Capture atomic"));
    assert_eq!(task["priority"], json!("high"));
    assert_eq!(task["due_date"], json!(due));
    assert_eq!(task["recurrence"], json!("weekly"));
    assert_eq!(task["recurrence_anchor"], json!(due));

    let error = harness.err(
        "create_capture_task",
        json!({ "title": "Bad recurrence", "priority": "medium", "dueDate": null, "recurrence": "yearly" }),
    );
    assert!(error.to_string().contains("Unsupported recurrence"));
}

#[test]
fn project_note_bisa_diubah_dari_editor() {
    let harness = Harness::new();
    let project = harness.ok(
        "create_project",
        json!({ "name": "Core", "description": "" }),
    );
    let note = harness.ok(
        "create_note",
        json!({ "title": "Direct note", "folder": "Work", "tags": "", "body": "body", "parentId": null, "projectId": null }),
    );
    assert_eq!(note["project_id"], Value::Null);

    let linked = harness.ok(
        "set_note_project",
        json!({ "noteId": note["id"], "projectId": project["id"] }),
    );
    assert_eq!(linked["project_id"], project["id"]);

    let unlinked = harness.ok(
        "set_note_project",
        json!({ "noteId": note["id"], "projectId": null }),
    );
    assert_eq!(unlinked["project_id"], Value::Null);

    let error = harness.err(
        "set_note_project",
        json!({ "noteId": note["id"], "projectId": 999_999 }),
    );
    assert!(error.to_string().contains("Project not found"));
}

#[test]
fn capture_recurring_tanpa_tanggal_memakai_waktu_dibuat_sebagai_anchor() {
    let harness = Harness::new();
    let task = harness.ok(
        "create_capture_task",
        json!({ "title": "Monthly tanpa tanggal", "priority": "medium", "dueDate": null, "recurrence": "monthly" }),
    );
    assert_eq!(task["due_date"], Value::Null);
    assert!(task["recurrence_anchor"].is_i64());
}

#[test]
fn clipboard_file_image_memilih_file_gambar_pertama() {
    let dir = TempWorkspace::new();
    let text = dir.path.join("notes.txt");
    let image = dir.path.join("screenshot.png");
    fs::write(&text, b"text").expect("text file");
    fs::write(&image, [137, 80, 78, 71]).expect("image file");

    let payload = clipboard_image_file(&[text, image])
        .expect("clipboard file image")
        .expect("image payload");

    assert_eq!(payload.name, "screenshot.png");
    assert_eq!(payload.mime_type, "image/png");
    assert_eq!(payload.bytes, vec![137, 80, 78, 71]);
}

#[test]
fn clipboard_image_payload_memakai_snake_case_untuk_renderer() {
    let payload = serde_json::to_value(ClipboardImage {
        name: "screenshot.png".to_string(),
        mime_type: "image/png".to_string(),
        bytes: vec![137, 80, 78, 71],
    })
    .expect("clipboard image serialization");

    assert_eq!(payload["name"], json!("screenshot.png"));
    assert_eq!(payload["mime_type"], json!("image/png"));
    assert_eq!(payload["bytes"], json!([137, 80, 78, 71]));
    assert!(payload.get("mimeType").is_none());
}
