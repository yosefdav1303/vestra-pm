# Vestra — Peta Flow Aplikasi

Dokumen ini diturunkan langsung dari kode, bukan dari rencana produk:

- `web/index.html` — struktur layar dan dialog
- `web/desktop-runtime.js` — seluruh perilaku renderer
- `src-tauri/src/lib.rs` — backend SQLite dan seluruh perintah IPC
- `PRD.md` — dipakai hanya sebagai pembanding di bagian terakhir

**Bentuk aplikasi:** desktop Tauri untuk Windows (`.exe` / `.msi`). Renderer `web/` dibundel ke dalam executable. Tidak ada server, tidak ada cloud, tidak ada APK Android.

---

## 1. Startup

```mermaid
sequenceDiagram
    autonumber
    participant U as Pengguna
    participant R as Renderer (web/)
    participant T as Tauri core
    participant B as Rust backend
    participant D as SQLite workspace.db

    U->>R: Buka Vestra.exe
    R->>T: invoke("bootstrap_workspace")
    T->>B: bootstrap_workspace(app)
    B->>D: buka / buat database
    B->>D: migrasi (schema_migrations, SCHEMA_VERSION)
    B->>B: pastikan folder Notes, Projects, Files, Exports
    B-->>R: WorkspaceStatus { root, database, schema_version, has_provider }
    R->>T: Promise.all(list_notes, list_tasks, list_projects, list_sprints, list_file_assets)
    R->>T: invoke("get_provider_settings")
    T->>D: baca tabel settings
    R->>R: isi state.notes / tasks / projects / sprints / files / provider
    R->>R: renderNotes, renderTasks, renderBoard, renderFiles
    R-->>U: Overview tampil + badge "SQLite ready"
```

Kalau `bootstrap_workspace` gagal, `loadWorkspace()` menangkap error dan menampilkan toast; aplikasi tetap terbuka dengan UI statis. Tidak ada layar onboarding dan tidak ada login — konsisten dengan kontrak zero-setup.

---

## 2. Navigasi

> **Catatan (renderer React, sejak Fase 4):** navigasi sekarang memakai React Router. Setiap modul adalah route nyata (`/overview`, `/notes`, `/scrum`, `/files`, `/assistant`, `/discover`, `/inbox`, `/archive`, `/settings`), jadi tidak ada lagi `display:none`, panel overlay yang dibangun ulang, atau `stopImmediatePropagation()`. Deep link bisa dibuka langsung, dan notch mengirim event `vestra:navigate` untuk pindah halaman. Diagram di bawah menggambarkan renderer **legacy** dan dipertahankan sebagai referensi perilaku.

Navigasi **bukan routing**. Semua modul berada di satu halaman `main`; berpindah layar berarti menyembunyikan elemen lain.

```mermaid
flowchart TD
    NAV["Klik sidebar (data-nav)"] --> SW{kind?}

    SW -->|overview| OV["closeRuntimeView()<br/>tampilkan semua section"]
    SW -->|notes / scrum / files / assistant| MOD["openModuleSection(kind)<br/>sembunyikan section lain,<br/>section target jadi 1/-1"]
    SW -->|inbox / archive| RT["openRuntimeView(kind)<br/>panel overlay .runtime-page"]
    SW -->|settings| ST["openDesktopSettings()<br/>modal AI providers"]

    OV --> MAIN["main: Overview"]
    MOD --> MAIN
    RT --> PANEL["panel dibuat ulang tiap kali dibuka<br/>(#runtime-view dihapus dulu)"]
    ST --> MODAL["#settings-dialog"]
```

Konsekuensi yang perlu diingat saat mengubah UI:

- `openModuleSection` menyembunyikan `main > section` dan `main > footer` lewat `display:none`, lalu mengembalikannya di `closeRuntimeView`. Setiap section baru di `main` otomatis ikut aturan ini.
- `openRuntimeView` membangun DOM dari string setiap kali dipanggil, jadi state panel selalu segar tetapi tidak ada persistensi scroll/selection di dalamnya.
- Klik nav memakai `stopImmediatePropagation()`, sehingga handler lain di `document` tidak ikut jalan.

---

## 3. Layar → perintah IPC

| Layar / aksi       | Perintah `invoke`                                                                                                                    | Efek di database                                         |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------- |
| Startup            | `bootstrap_workspace`                                                                                                                | buka DB + migrasi + folder workspace                     |
| Semua layar        | `list_notes`, `list_tasks`, `list_projects`, `list_sprints`, `list_file_assets`                                                      | baca                                                     |
| Notes — buat       | `create_note`                                                                                                                        | `INSERT notes`                                           |
| Notes — edit       | `update_note`                                                                                                                        | `UPDATE notes`                                           |
| Notes — arsip      | `archive_note`                                                                                                                       | `UPDATE notes.folder = 'Archive'`                        |
| Notes — hapus      | `delete_note`                                                                                                                        | `DELETE notes`                                           |
| Notes — jadi task  | `convert_note_to_task`                                                                                                               | `INSERT tasks (needs_triage=1, source_note_id)`          |
| Notes — proyek     | `create_project`                                                                                                                     | `INSERT projects`                                        |
| Scrum — sprint     | `create_sprint`                                                                                                                      | `INSERT sprints`                                         |
| Scrum — status     | `set_task_status`                                                                                                                    | `UPDATE tasks.status` + `completed_at`                   |
| Quick add — task   | `create_task`                                                                                                                        | `INSERT tasks (status='todo', needs_triage=1)`           |
| Inbox — rapikan    | `triage_task`                                                                                                                        | `UPDATE tasks SET project_id, sprint_id, needs_triage=0` |
| Inbox — arsip      | `archive_task`                                                                                                                       | `UPDATE tasks SET status='cancelled', needs_triage=0`    |
| Inbox — buang      | `dismiss_task`                                                                                                                       | `dismissed_at` diisi                                     |
| Archive — pulihkan | `restore_task`                                                                                                                       | `status='todo', needs_triage=1, dismissed_at=NULL`       |
| Files — impor      | `import_file_bytes`                                                                                                                  | salin byte ke folder + `INSERT file_assets` (maks 50 MB) |
| Files — pratinjau  | `preview_file_asset`                                                                                                                 | baca file, ambil teks maks 256 KB                        |
| Files — buka       | `open_file_asset`                                                                                                                    | buka dengan aplikasi default Windows                     |
| Search             | `search_workspace`                                                                                                                   | query lintas notes/tasks/files/projects                  |
| Settings — simpan  | `save_provider_settings`                                                                                                             | `INSERT/UPDATE settings` (tanpa API key)                 |
| Settings — storage | `export_workspace_backup`, `export_workspace_copy`, `check_workspace_integrity`, `restore_workspace_backup`, `open_workspace_folder` | file di `Exports/`                                       |
| Assistant          | `get_provider_settings` lalu HTTP ke provider                                                                                        | tidak menulis ke DB                                      |

Perintah yang ada di backend tetapi **tidak dipanggil renderer**: `set_task_sprint`, `register_file_asset`.

---

## 4. Loop inti: konteks → tindakan

```mermaid
flowchart LR
    subgraph CAPTURE["Capture"]
        QN["Quick add → New note"]
        QT["Quick add → New task"]
        QF["Quick add → Upload file"]
    end

    subgraph STORE["SQLite lokal"]
        N[(notes)]
        TK[(tasks)]
        FA[(file_assets)]
        PR[(projects)]
        SP[(sprints)]
    end

    subgraph TRIAGE["Inbox (needs_triage = 1)"]
        IN["Daftar item belum punya konteks"]
    end

    subgraph EXEC["Eksekusi"]
        SB["Scrum board<br/>todo → in_progress → review → done"]
    end

    QN --> N
    QT --> TK
    QF --> FA
    N -->|convert_note_to_task| TK
    TK -->|needs_triage=1| IN
    IN -->|triage_task| PR
    IN -->|triage_task| SP
    IN -->|archive_task / dismiss_task| ARC["Archive / dibuang"]
    PR --> SB
    SP --> SB
    SB -->|set_task_status| TK
    ARC -->|restore_task| IN
    FA -->|preview / open| RD["Reader / aplikasi default"]
    N -->|konteks| AS["Assistant"]
    FA -->|konteks| AS
    TK -->|konteks| AS
    AS -->|Draft task from sources| QT
```

Alur ini adalah versi implementasi dari "Core Flow" di `PRD.md`. Bedanya: tidak ada langkah review harian otomatis, dan penempatan task ke sprint tidak melewati pemilihan sprint oleh pengguna (lihat bagian 9).

---

## 5. State machine task

Backend memvalidasi transisi di `transition_allowed()`. Transisi yang tidak valid ditolak dengan error, bukan diam-diam diabaikan.

```mermaid
stateDiagram-v2
    [*] --> backlog: create_task / convert_note_to_task
    backlog --> todo
    backlog --> in_progress
    backlog --> done
    backlog --> cancelled
    todo --> backlog
    todo --> in_progress
    todo --> done
    todo --> cancelled
    in_progress --> todo
    in_progress --> review
    in_progress --> done
    in_progress --> cancelled
    review --> in_progress
    review --> todo
    review --> done
    review --> cancelled
    done --> backlog: reopen terkonfirmasi
    done --> todo: reopen terkonfirmasi
    done --> in_progress: reopen terkonfirmasi
    done --> review: reopen terkonfirmasi
    cancelled --> todo: reopen eksplisit
    done --> [*]
    cancelled --> [*]
```

Catatan: `todo → review` dan `in_progress → backlog` **tidak** diizinkan langsung; Review harus lewat `in_progress`, sedangkan kembali ke Backlog dari pekerjaan aktif lewat `todo`. `done` dapat dibuka kembali ke kolom aktif mana pun, tetapi drag board menampilkan konfirmasi karena `completed_at` akan dikosongkan.

Dua jalur pembuangan di Inbox berperilaku beda:

- `archive_task` → `status='cancelled'`, `needs_triage=0`. Task muncul di Archive dan bisa di-restore.
- `dismiss_task` → hanya mengisi `dismissed_at` dan `needs_triage=0`. Status tidak berubah, jadi task hilang dari Inbox tetapi masih ada di board. Tidak ada tombol restore untuk jalur ini.

Layar Archive menampilkan maksimal 8 note (`folder='Archive'`) + 8 task (`status='cancelled'`).

---

## 6. Files

```mermaid
flowchart TD
    PICK["#file-input change"] --> READ["FileReader → ArrayBuffer"]
    READ --> FOLDER["#file-folder<br/>Files / Projects / Notes / Exports"]
    FOLDER --> IMP["import_file_bytes(name, mimeType, bytes, folder)"]
    IMP --> SIZE{"≤ 50 MB?"}
    SIZE -->|tidak| ERR["Error: file terlalu besar"]
    SIZE -->|ya| COPY["salin ke <workspace>/<folder>/"]
    COPY --> META["INSERT file_assets<br/>name, relative_path, mime_type,<br/>size_bytes, folder, index_status"]
    META --> LIST["renderFiles()"]
    LIST --> PREV["preview_file_asset<br/>teks maks 256 KB"]
    LIST --> OPEN["open_file_asset<br/>aplikasi default OS"]
    LIST --> ASK["data-ask-file → fokus Assistant"]
```

Isi file **belum diindeks**. Pratinjau membaca isi file saat diminta, dan pencarian hanya mencocokkan metadata (nama, tipe), bukan isi dokumen.

---

## 7. Assistant

```mermaid
sequenceDiagram
    autonumber
    participant U as Pengguna
    participant R as Renderer
    participant B as Rust backend
    participant P as LLM provider

    U->>R: Kirim pertanyaan (#chat-form)
    R->>R: appendBubble("user", question)
    R->>B: search_workspace(question)
    Note over R,B: ditambah maks 4 kata kunci > 4 huruf,<br/>hasil digabung, diambil maks 6 hit
    B-->>R: hits[] dari notes/tasks/files/projects
    alt provider siap (model + url + API key sesi)
        R->>P: POST /chat/completions (non-streaming)
        P-->>R: teks jawaban
    else provider belum siap
        R->>R: jawaban lokal dari hits, tanpa panggilan jaringan
    end
    R->>R: tampilkan jawaban + daftar sumber yang bisa diklik
    R->>R: tombol "Draft task from sources"
    U->>R: klik Draft task
    R->>R: buka #task-dialog terisi judul + sumber
    R->>B: create_task (setelah pengguna submit)
```

Poin keamanan yang benar-benar berlaku:

- API key hanya hidup di `state.apiKey` (memory renderer) untuk satu sesi. `save_provider_settings` hanya menyimpan `kind`, `name`, `model`, `url`.
- Provider hanya dipanggil kalau model, base URL, dan API key tersedia (Ollama dikecualikan dari syarat key).
- Tidak ada streaming, tidak ada tool calling, tidak ada eksekusi aksi otomatis dari jawaban model. Task hanya dibuat setelah pengguna menekan submit di dialog.

---

## 8. Pencarian

```mermaid
flowchart LR
    IN["#global-search (input)"] --> Q["search_workspace(query)"]
    Q --> HITS["SearchHit[]<br/>entity_type + id + title"]
    HITS --> PANEL["openSearchResults()<br/>panel overlay"]
    HITS --> AS["findLocalHits() untuk Assistant"]
```

`search_workspace` mencakup notes, tasks, files, dan projects. Hasil diklik → panel ditutup dan modul terkait difokuskan.

---

## 9. Data, backup, restore

```mermaid
flowchart TD
    DB[("workspace.db")] --> EXP1["export_workspace_backup<br/>SQLite Backup API + integrity_check"]
    EXP1 --> F1["Exports/*.db"]

    DB --> EXP2["export_workspace_copy"]
    F1 --> EXP2
    EXP2 --> F2["folder workspace mandiri<br/>snapshot + manifest.json +<br/>managed files + SHA-256"]

    F1 --> RES["restore_workspace_backup(bytes)"]
    RES --> VAL{"snapshot valid?"}
    VAL -->|tidak| E["Error, workspace aktif tidak disentuh"]
    VAL -->|ya| NEW["folder Restored-&lt;timestamp&gt;"]
```

Workspace aktif **tidak pernah** ditimpa oleh restore. Lokasi data: `<app data Windows>/workspace/` dengan `workspace.db`, `Notes/`, `Projects/`, `Files/`, `Exports/`.

---

## 10. Invariant yang berlaku di seluruh aplikasi

1. **Satu sumber kebenaran:** SQLite. `state` di renderer hanyalah salinan; setiap mutasi harus lewat perintah Rust.
2. **Kontrak tulis:** `invoke → tulis DB → loadWorkspace() → buka ulang view → toast`. Tidak ada optimistic update permanen.
3. **Transisi status divalidasi backend**, bukan hanya di UI.
4. **Tidak ada jaringan** kecuali `callProvider` saat provider dikonfigurasi. Semua fitur lain bekerja offline.
5. **API key tidak pernah dipersistensi** ke SQLite maupun `localStorage`.

---

## 11. Yang belum tersambung (temuan dari kode)

Bagian ini melengkapi flow di atas; semuanya berasal dari kode, bukan asumsi.

| Temuan                                                                                     | Bukti                                                                         | Dampak                                                              |
| ------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| Inbox menaruh task ke `state.projects[0]` dan `state.activeSprint`, bukan pilihan pengguna | `desktop-runtime.js` handler `triage_task`                                    | Triage tidak sesuai PRD 7.3 — pengguna tidak memilih project/sprint |
| `set_task_sprint` tidak dipanggil renderer                                                 | hanya ada di `lib.rs`                                                         | Memindah task antar sprint belum ada jalurnya di UI                 |
| `register_file_asset` tidak dipanggil renderer                                             | hanya ada di `lib.rs`                                                         | Impor hanya lewat byte upload, bukan path                           |
| Isi file tidak diindeks; pratinjau dibaca saat diminta                                     | `preview_file_asset`, `MAX_PREVIEW_BYTES`                                     | Pencarian tidak menemukan isi dokumen                               |
| Tidak ada streaming jawaban provider                                                       | `callProvider` non-streaming                                                  | UX assistant menunggu respons penuh                                 |
| Tidak ada OS credential vault                                                              | `save_provider_settings` tanpa field key                                      | Key hilang setiap restart                                           |
| Modul `Projects` di PRD tidak punya layar sendiri                                          | nav hanya overview/notes/scrum/files/assistant/inbox/archive/settings         | Project hanya bisa dibuat, belum ada halaman detail                 |
| Note di Archive tidak bisa di-restore dari UI                                              | `openRuntimeView("archive")` hanya menambah tombol Restore untuk `entry.task` | Satu-satunya jalan keluar adalah `update_note` dengan folder lain   |
