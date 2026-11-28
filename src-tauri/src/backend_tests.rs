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
use tauri::test::{mock_builder, INVOKE_KEY};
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
    _app: MockApp,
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
            .build(tauri::generate_context!())
            .expect("mock tauri app");
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("mock webview");

        Self {
            _app: app,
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
    assert!(!status["has_provider"].as_bool().unwrap());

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
    assert_eq!(task["status"], "todo");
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

    // todo -> blocked tidak boleh langsung.
    harness.err(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "blocked" }),
    );

    let in_progress = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "in_progress" }),
    );
    assert_eq!(in_progress["status"], "in_progress");
    assert_eq!(in_progress["needs_triage"], true);

    let done = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "done" }),
    );
    assert_eq!(done["status"], "done");

    // done hanya bisa dibuka ke todo.
    harness.err(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "in_progress" }),
    );

    let reopened = harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "todo" }),
    );
    assert_eq!(reopened["status"], "todo");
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
fn task_dengan_konteks_saat_dibuat_tidak_masuk_antrean_triage() {
    let harness = Harness::new();

    let project = harness.ok(
        "create_project",
        json!({ "name": "Vestra", "description": "Project inti" }),
    );
    let project_id = project["id"].as_i64().unwrap();
    let sprint = harness.ok(
        "create_sprint",
        json!({ "name": "Sprint 1", "goal": "Selesaikan renderer", "projectId": project_id }),
    );
    let sprint_id = sprint["id"].as_i64().unwrap();

    let task = harness.ok(
        "create_task",
        json!({ "title": "Langsung ke board", "description": "", "priority": "high", "projectId": project_id, "sprintId": sprint_id }),
    );
    assert_eq!(task["needs_triage"], false);
    assert_eq!(task["project_id"], project_id);
    assert_eq!(task["sprint_id"], sprint_id);

    let without_context = harness.ok(
        "create_task",
        json!({ "title": "Masih mentah", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    assert_eq!(without_context["needs_triage"], true);
}

#[test]
fn triage_menolak_sprint_yang_tidak_cocok_dengan_project() {
    let harness = Harness::new();

    let project = harness.ok(
        "create_project",
        json!({ "name": "Project A", "description": "" }),
    );
    let other_project = harness.ok(
        "create_project",
        json!({ "name": "Project B", "description": "" }),
    );
    let sprint = harness.ok(
        "create_sprint",
        json!({ "name": "Sprint A", "goal": "", "projectId": project["id"] }),
    );
    let task = harness.ok(
        "create_task",
        json!({ "title": "Legacy mismatch", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );

    let error = harness.err(
        "triage_task",
        json!({ "taskId": task["id"], "projectId": other_project["id"], "sprintId": sprint["id"] }),
    );
    assert!(error
        .as_str()
        .unwrap_or_default()
        .contains("different project"));

    let still_pending = harness
        .ok("list_tasks", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == task["id"])
        .unwrap()
        .clone();
    assert_eq!(still_pending["needs_triage"], true);
}

#[test]
fn project_yang_diarsipkan_bisa_dikembalikan() {
    let harness = Harness::new();

    let project = harness.ok(
        "create_project",
        json!({ "name": "Vestra", "description": "Project inti" }),
    );
    let id = project["id"].as_i64().unwrap();

    let archived = harness.ok("archive_project", json!({ "projectId": id }));
    assert_eq!(archived["status"], "archived");

    let restored = harness.ok("restore_project", json!({ "projectId": id }));
    assert_eq!(restored["status"], "active");
    assert_eq!(restored["id"], id);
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
    assert_eq!(dismissed["status"], "todo");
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

    let copy_path = harness.ok("export_workspace_copy", json!({}));
    let copy_path = copy_path.as_str().unwrap();
    assert!(Path::new(copy_path).join("manifest.json").exists());
    // Database salinan disimpan di `.vestra/`, sama seperti workspace asli.
    assert!(Path::new(copy_path).join(".vestra/workspace.db").exists());
    assert!(Path::new(copy_path).join("Files/dokumen.txt").exists());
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
fn task_deadline_dan_recurring_tersimpan_lalu_dibuat_ulang_saat_selesai() {
    let harness = Harness::new();
    let now = now_unix();
    let created = harness.ok(
        "create_task",
        json!({ "title": "Backup workspace", "description": "", "priority": "medium", "projectId": null, "sprintId": null, "dueAt": now, "recurrence": "daily" }),
    );
    assert_eq!(created["due_at"], now);
    assert_eq!(created["recurrence"], "daily");

    let id = created["id"].as_i64().unwrap();
    harness.ok(
        "set_task_status",
        json!({ "taskId": id, "nextStatus": "done" }),
    );
    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().any(|task| {
        task["status"] == "todo" && task["recurrence"] == "daily" && task["due_at"] == now + 86_400
    }));
}

#[test]
fn update_schedule_bisa_mengubah_deadline_dan_recurring() {
    let harness = Harness::new();
    let created = harness.ok(
        "create_task",
        json!({ "title": "Review board", "description": "", "priority": "medium", "projectId": null, "sprintId": null }),
    );
    let id = created["id"].as_i64().unwrap();
    let due = now_unix() + 86_400;
    let updated = harness.ok(
        "update_task_schedule",
        json!({ "taskId": id, "dueAt": due, "recurrence": "weekly" }),
    );
    assert_eq!(updated["due_at"], due);
    assert_eq!(updated["recurrence"], "weekly");
}

#[test]
fn note_task_link_dan_backlinks_bisa_dibaca() {
    let harness = Harness::new();
    let note = harness.ok(
        "create_note",
        json!({ "title": "Riset onboarding", "folder": "Research", "tags": "", "body": "Konteks utama" }),
    );
    let note_id = note["id"].as_i64().unwrap();
    let task = harness.ok(
        "create_task",
        json!({ "title": "Pole UI", "description": "", "priority": "high", "projectId": null, "sprintId": null }),
    );
    let task_id = task["id"].as_i64().unwrap();
    harness.ok(
        "link_note_task",
        json!({ "noteId": note_id, "taskId": task_id }),
    );
    harness.ok(
        "create_note",
        json!({ "title": "Daily log", "folder": "Daily", "tags": "", "body": "Hari ini membahas Riset onboarding" }),
    );

    let backlinks = harness.ok("list_note_backlinks", json!({ "noteId": note_id }));
    assert_eq!(backlinks["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(backlinks["tasks"][0]["id"], task_id);
    assert_eq!(backlinks["notes"].as_array().unwrap().len(), 1);
    assert_eq!(backlinks["notes"][0]["title"], "Daily log");
}

#[test]
fn daily_note_idempotent_untuk_tanggal_yang_sama() {
    let harness = Harness::new();
    let first = harness.ok(
        "get_or_create_daily_note",
        json!({ "dateKey": "2026-11-30", "title": "30 November 2026" }),
    );
    let second = harness.ok(
        "get_or_create_daily_note",
        json!({ "dateKey": "2026-11-30", "title": "30 November 2026" }),
    );
    assert_eq!(first["id"], second["id"]);
    assert_eq!(first["folder"], "Daily");
    assert_eq!(first["tags"], "daily:2026-11-30");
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
fn recurring_tidak_menduplikasi_saat_done_diulang_dan_membawa_link_note() {
    let harness = Harness::new();
    let note = harness.ok(
        "create_note",
        json!({ "title": "Konteks backup", "folder": "Work", "tags": "", "body": "isi" }),
    );
    let note_id = note["id"].as_i64().unwrap();
    let now = now_unix();
    let created = harness.ok(
        "create_task",
        json!({ "title": "Backup terjadwal", "description": "", "priority": "medium", "projectId": null, "sprintId": null, "dueAt": now, "recurrence": "daily" }),
    );
    let task_id = created["id"].as_i64().unwrap();
    harness.ok(
        "link_note_task",
        json!({ "noteId": note_id, "taskId": task_id }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task_id, "nextStatus": "done" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task_id, "nextStatus": "done" }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    assert_eq!(tasks.as_array().unwrap().len(), 2);
    let backlinks = harness.ok("list_note_backlinks", json!({ "noteId": note_id }));
    assert_eq!(backlinks["tasks"].as_array().unwrap().len(), 2);
}

#[test]
fn recurring_mingguan_dan_overdue_dijadwalkan_ke_masa_depan() {
    let harness = Harness::new();
    let overdue = now_unix() - (3 * 86_400);
    let daily = harness.ok(
        "create_task",
        json!({ "title": "Daily overdue", "description": "", "priority": "medium", "projectId": null, "sprintId": null, "dueAt": overdue, "recurrence": "daily" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": daily["id"], "nextStatus": "done" }),
    );
    let now = now_unix();
    let weekly = harness.ok(
        "create_task",
        json!({ "title": "Weekly review", "description": "", "priority": "medium", "projectId": null, "sprintId": null, "dueAt": now, "recurrence": "weekly" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": weekly["id"], "nextStatus": "done" }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    let next_daily = tasks
        .iter()
        .find(|task| task["title"] == "Daily overdue" && task["status"] == "todo")
        .expect("next daily occurrence");
    assert!(next_daily["due_at"].as_i64().unwrap() > now_unix());
    let next_weekly = tasks
        .iter()
        .find(|task| task["title"] == "Weekly review" && task["status"] == "todo")
        .expect("next weekly occurrence");
    assert_eq!(next_weekly["due_at"], now + 604_800);
}

#[test]
fn recurring_yang_dibuka_ulang_tidak_membuat_successor_ganda() {
    let harness = Harness::new();
    let now = now_unix();

    let created = harness.ok(
        "create_task",
        json!({ "title": "Minum air", "description": "", "priority": "medium", "projectId": null, "sprintId": null, "dueAt": now, "recurrence": "daily" }),
    );
    let task_id = created["id"].as_i64().unwrap();

    harness.ok(
        "set_task_status",
        json!({ "taskId": task_id, "nextStatus": "done" }),
    );
    let tasks_after_first_done = harness.ok("list_tasks", json!({}));
    let successor_id = tasks_after_first_done
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["id"].as_i64().unwrap() != task_id)
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let rescheduled_due = now + 10 * 86_400;
    harness.ok(
        "update_task_schedule",
        json!({ "taskId": successor_id, "dueAt": rescheduled_due, "recurrence": "daily" }),
    );

    harness.ok(
        "set_task_status",
        json!({ "taskId": task_id, "nextStatus": "todo" }),
    );
    harness.ok(
        "set_task_status",
        json!({ "taskId": task_id, "nextStatus": "done" }),
    );

    let tasks = harness.ok("list_tasks", json!({}));
    let tasks = tasks.as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let successors: Vec<&Value> = tasks
        .iter()
        .filter(|task| task["id"].as_i64().unwrap() != task_id && task["status"] == "todo")
        .collect();
    assert_eq!(successors.len(), 1);
    assert_eq!(successors[0]["due_at"].as_i64().unwrap(), rescheduled_due);
}

#[test]
fn daily_note_tetap_ditemukan_saat_tag_tambahan_disimpan() {
    let harness = Harness::new();
    let created = harness.ok(
        "get_or_create_daily_note",
        json!({ "dateKey": "2026-11-29", "title": "29 November 2026" }),
    );
    let id = created["id"].as_i64().unwrap();

    harness.ok(
        "update_note",
        json!({ "noteId": id, "title": "29 November 2026", "folder": "Daily", "tags": "daily:2026-11-29, work", "body": "agenda" }),
    );

    let reopened = harness.ok(
        "get_or_create_daily_note",
        json!({ "dateKey": "2026-11-29", "title": "29 November 2026" }),
    );
    assert_eq!(reopened["id"], id);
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
fn backlink_memakai_kecocokan_literal_bukan_wildcard_sql() {
    let harness = Harness::new();
    let source = harness.ok(
        "create_note",
        json!({ "title": "100%_selesai", "folder": "Work", "tags": "", "body": "sumber" }),
    );
    let source_id = source["id"].as_i64().unwrap();
    harness.ok(
        "create_note",
        json!({ "title": "mention literal", "folder": "Work", "tags": "", "body": "lihat 100%_selesai" }),
    );
    harness.ok(
        "create_note",
        json!({ "title": "mention beda kapital", "folder": "Work", "tags": "", "body": "lihat 100%_SELESAI" }),
    );
    harness.ok(
        "create_note",
        json!({ "title": "mirip tapi bukan mention", "folder": "Work", "tags": "", "body": "lihat 100abcXselesai" }),
    );

    let backlinks = harness.ok("list_note_backlinks", json!({ "noteId": source_id }));
    let notes = backlinks["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().any(|note| note["title"] == "mention literal"));
    assert!(notes
        .iter()
        .any(|note| note["title"] == "mention beda kapital"));
}

#[test]
fn migrasi_v5_membersihkan_flag_triage_pada_task_yang_sudah_punya_konteks() {
    let dir = TempWorkspace::new();
    let database = dir.path.join("workspace.db");
    let now = now_unix();
    {
        let connection = open_database(&database).expect("initial database");
        connection
            .execute(
                "INSERT INTO projects(name, description, status, created_at, updated_at) VALUES ('Vestra', '', 'active', ?1, ?1)",
                params![now],
            )
            .unwrap();
        let project_id = connection.last_insert_rowid();
        connection
            .execute(
                "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, needs_triage, due_at, recurrence, created_at, updated_at) VALUES ('Legacy assigned', '', 'todo', 'medium', ?1, NULL, 1, NULL, 'none', ?2, ?2)",
                params![project_id, now],
            )
            .unwrap();
        connection
            .execute_batch("DELETE FROM schema_migrations; INSERT INTO schema_migrations(version, applied_at) VALUES (4, 1);")
            .unwrap();
    }

    let connection = open_database(&database).expect("migrated database");
    let needs_triage: i64 = connection
        .query_row(
            "SELECT needs_triage FROM tasks WHERE title = 'Legacy assigned'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(needs_triage, 0);
}
