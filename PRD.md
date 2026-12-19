# PRD — Vestra Productivity

**Status:** Desktop MVP v0.4 — packaged Windows build sudah diverifikasi lokal; fitur produksi yang belum ada tetap ditandai eksplisit  
**Tanggal:** 14 September 2026  
**Platform awal:** Desktop, Windows-first untuk validasi awal  
**Prioritas visual:** Dark mode sebagai default

**Catatan validasi:** keputusan stack dan referensi GitHub ditinjau ulang pada 14 September 2026. `index.html` adalah source renderer internal; pengguna menjalankan executable/installer Tauri, bukan URL. Build lokal menghasilkan executable, MSI, dan NSIS installer; SQLite dibundel melalui backend Rust.

**Yang sudah berjalan pada desktop MVP:** bootstrap workspace lokal, migrasi SQLite, persistence notes/tasks/projects/file metadata/provider metadata, local workspace search lintas entity, create/edit/delete note, task status dan sprint assignment, create project/sprint, task modal, import file ke folder workspace dengan folder whitelist, text preview, open file dengan aplikasi desktop default, membuka folder workspace, export database menggunakan SQLite Backup API dengan integrity check dan nama unik, export workspace copy yang membawa snapshot database, manifest path/size/SHA-256, dan managed files terdaftar, restore snapshot database tervalidasi ke workspace baru tanpa menimpa workspace aktif, serta Assistant grounded lokal dengan citation/draft task.

**Yang belum diklaim selesai:** streaming provider, penyimpanan API secret di OS credential vault, parser dan indexing isi file, agent tool runtime dengan approval, serta reader native penuh. Live provider request non-streaming sudah tersedia setelah pengguna mengisi provider dan API key; key hanya berada di memory sesi.

## 1. Ringkasan Produk

Vestra adalah desktop productivity workspace yang membantu pengguna mengubah konteks yang tersebar menjadi tindakan yang jelas.

Produk ini menggabungkan:

- Notes untuk menangkap dan mengembangkan ide.
- Inbox untuk menampung input mentah sebelum dirapikan.
- Scrum workspace untuk mengubah ide menjadi backlog, sprint, dan task.
- File library dan reader untuk membuka dokumen kerja.
- Assistant untuk memahami hubungan antara notes, files, task, dan sprint.
- Review harian untuk melihat progres dan menjaga fokus.

### Product thesis

Vestra bukan aplikasi note-taking dengan chatbot tambahan. Vestra adalah sistem alur kerja:

    Capture → Organize → Understand → Execute → Review

Nilai utama muncul ketika pengguna dapat mengambil sebuah note atau file, menemukan insight dengan Assistant, mengubah insight menjadi task, memasukkannya ke sprint, lalu melihat hasilnya kembali di review harian.

## 2. Masalah yang Diselesaikan

Pengguna desktop sering bekerja di banyak tempat sekaligus:

- Catatan berada di aplikasi note.
- Task dan sprint berada di project management tool.
- File berada di folder atau cloud drive.
- Jawaban AI berada di chat yang tidak memiliki konteks pekerjaan.

Akibatnya, pengguna kehilangan hubungan antara sumber informasi, keputusan, dan tindakan. Mereka menghabiskan waktu memindahkan konteks, mencari file, dan mengingat kembali alasan di balik sebuah task.

Vestra menyatukan konteks tersebut dalam satu workspace yang local-first, ringkas, dan dapat ditindaklanjuti.

## 3. Target Pengguna

### Primary user

Knowledge worker yang bekerja mandiri atau dalam tim kecil: product manager, designer, developer, researcher, founder, dan creator.

Karakteristiknya:

- Mengelola banyak ide, dokumen, dan keputusan.
- Membutuhkan task board tetapi tidak ingin project management tool yang berat.
- Sering membaca PDF, DOCX, spreadsheet, atau Markdown.
- Ingin memakai AI dengan konteks milik sendiri.
- Mengutamakan desktop, kecepatan, dan kontrol data.

### Secondary user

Tim kecil yang membutuhkan workspace bersama, tetapi fitur kolaborasi real-time bukan fokus versi pertama.

## 4. Tujuan Produk

### Product goals

1. Membuat pengguna dapat menangkap note, task, atau file dalam hitungan detik.
2. Membuat pengguna dapat mengubah konteks mentah menjadi task yang terstruktur.
3. Membuat Assistant menjawab berdasarkan sumber yang terlihat dan dapat diverifikasi.
4. Membuat pengguna dapat melihat fokus hari ini tanpa membuka banyak aplikasi.
5. Menjaga data pengguna tetap mudah dipahami, mudah dicari, dan tidak terkunci pada chat AI.

### Non-goals versi pertama

- Menjadi Jira atau project management suite untuk organisasi besar.
- Menjadi editor Word/Excel/PDF penuh.
- Menjadi chatbot umum tanpa hubungan dengan workspace.
- Menjalankan agent otonom yang mengubah task atau file tanpa konfirmasi.
- Menyediakan mobile app.
- Menyediakan kolaborasi real-time sebagai fitur wajib.

## 5. Core Flow Produk

### Flow utama: dari konteks ke tindakan

1. Pengguna membuka Vestra dan melihat Overview.
2. Pengguna menangkap input melalui Quick add: note, task, atau file.
3. Input masuk ke Inbox jika belum memiliki konteks yang jelas.
4. Pengguna merapikan input menjadi note, task, atau item backlog.
5. Pengguna membuka file atau memilih note sebagai konteks.
6. Assistant membantu merangkum, menemukan hubungan, atau mengekstrak keputusan.
7. Pengguna mengonfirmasi insight yang ingin dijadikan task.
8. Task ditempatkan ke backlog atau sprint aktif.
9. Pengguna menjalankan task dari Scrum board.
10. Pada akhir hari atau sprint, Vestra menampilkan review progres dan keputusan yang masih terbuka.

### Contoh end-to-end

Pengguna menerima Product discovery brief.pdf.

1. File di-upload ke Files.
2. Vestra mengindeks file dan menampilkan preview.
3. Pengguna memilih Ask Assistant.
4. Assistant menjawab: ringkasan, risiko, keputusan, dan pertanyaan terbuka dengan citation ke halaman atau bagian file.
5. Pengguna memilih Create task dari salah satu insight.
6. Task masuk ke Inbox dengan link kembali ke file sumber.
7. Pengguna memberi prioritas dan memasukkannya ke Sprint 24.
8. Task dikerjakan di Scrum board.
9. Review harian menghubungkan task selesai dengan file dan note yang mendasarinya.

## 6. Information Architecture

### Primary navigation

- Overview: command center untuk fokus dan ringkasan workspace.
- Notes: daftar, editor, tag, backlink, dan note preview.
- Projects: daftar project dan detail dengan tab Tasks, Notes, Files, serta Review; Scrum adalah view opsional di dalam project.
- Files: library, upload, preview, metadata, dan indexing status.
- Assistant: chat grounded dengan konteks workspace.

### Secondary navigation

- Inbox: input yang belum dirapikan.
- Archive: note, task, dan file yang tidak aktif.
- Settings: workspace, model provider, storage, shortcut, dan privacy.

## 7. Modul dan Persyaratan Fungsional

### 7.1 Overview / Command center

Overview harus menjawab tiga pertanyaan dalam satu layar:

- Apa yang penting hari ini?
- Apa yang sedang berjalan di sprint?
- Konteks apa yang bisa membantu pekerjaan berikutnya?

Komponen minimum:

- Daily focus dan progress.
- Daftar task hari ini.
- Preview notes terbaru atau pinned note.
- Ringkasan sprint aktif.
- Recent files.
- Assistant panel dengan prompt yang relevan.

Overview tidak boleh menjadi dashboard penuh metrik. Satu focal point harus tetap berada pada pekerjaan berikutnya.

### 7.2 Notes

P0:

- Buat, edit, archive, pin, dan delete note.
- Markdown atau block-based editing sederhana.
- Tag dan pencarian full-text.
- Link note ke task, sprint, dan file.
- Preview note tanpa meninggalkan konteks workspace.

P1:

- Backlink dan related notes.
- Template note untuk meeting, research, dan retro.
- Command palette untuk membuat task dari teks terpilih.

### 7.3 Inbox

Inbox adalah tempat aman untuk input mentah. Item tidak boleh hilang hanya karena belum dikategorikan.

Jenis input:

- Text note.
- Task singkat.
- Link.
- File.

Setiap item Inbox harus memiliki aksi minimal: convert to note, convert to task, move to sprint, archive, atau delete dengan konfirmasi.

### 7.4 Scrum

P0:

- Backlog.
- Sprint aktif.
- Board Backlog, To do, In progress, Review, Done.
- Task title, description, priority, estimate, assignee, due date, dan source link.
- Perubahan status yang eksplisit dan mudah dipahami.
- Progress sprint berbasis task atau story point.

P1:

- Sprint planning view.
- Retrospective note otomatis.
- Task dependency ringan.

Scrum di Vestra harus cukup untuk eksekusi personal atau tim kecil, tetapi tidak membawa kompleksitas enterprise project management.

### 7.5 Files dan Reader

Format awal yang diprioritaskan:

- PDF.
- DOCX.
- XLSX.
- PPTX.
- Markdown.
- TXT.

P0:

- Upload file.
- Metadata nama, tipe, ukuran, tanggal, dan status indexing.
- Preview atau reader sesuai kemampuan format.
- Search dalam file jika tersedia.
- Link file ke note, task, dan percakapan Assistant.
- Status indexed, indexing, failed, dan unsupported.

Reader dan Assistant adalah dua hal berbeda: reader membantu pengguna membaca sumber, Assistant membantu memahami dan menghubungkan sumber.

### 7.6 Assistant

Assistant harus berfungsi sebagai context layer, bukan chatbot terpisah.

P0:

- Chat berdasarkan workspace, note terpilih, file terpilih, atau sprint aktif.
- Suggested prompts sesuai konteks layar.
- Ringkasan, ekstraksi keputusan, pencarian hubungan, dan pembuatan draft task.
- Citation ke sumber jawaban.
- Tombol untuk mengubah hasil menjadi note atau task.
- Konfirmasi sebelum membuat atau mengubah data.

Guardrails:

- Assistant menyatakan ketika tidak menemukan sumber yang cukup.
- Jawaban tidak boleh mengklaim data tersimpan jika pengguna belum mengonfirmasi.
- Draft action dan saved action harus terlihat berbeda.
- Data sensitif tidak dikirim ke provider eksternal tanpa konfigurasi dan persetujuan pengguna.

## 8. Dark Mode dan UI/UX Direction

Dark mode adalah mode default, bukan sekadar inversi warna dari mockup light mode.

### Visual principles

- Gunakan satu focal point pada setiap layar.
- Bedakan page, sidebar, surface, elevated surface, dan modal dengan tone yang bertingkat.
- Gunakan border transparan untuk struktur dan shadow halus untuk elevation.
- Hindari canvas hitam pekat dan teks putih murni.
- Gunakan neutral foreground untuk primary action ala shadcn/ui; emerald untuk success, amber untuk attention, dan rose untuk destructive state.
- Jangan membuat semua card memiliki emphasis yang sama.

### Token awal

- Page: #09090b.
- Sidebar: #0f0f10.
- Surface: #18181b.
- Elevated surface: #27272a.
- Border: rgba(255, 255, 255, 0.12).
- Primary: #fafafa.
- Primary foreground: #18181b.
- Primary soft: #27272a.
- Foreground: #fafafa.
- Muted foreground: #a1a1aa.
- Success: #34d399.
- Warning: #fbbf24.
- Destructive: #f87171.

### Interaction rules

- Target klik minimum 32px, preferred 36–40px.
- Transition state memakai properti yang berubah saja dan selesai di bawah 300ms.
- Pressed state menggunakan scale 0.96.
- Hover tidak boleh menjadi satu-satunya penanda state.
- Focus ring harus terlihat pada keyboard navigation.
- Animasi keluar lebih lembut daripada animasi masuk.
- Hormati prefers-reduced-motion.
- Icon stroke mengikuti bobot teks dan tidak berubah-ubah antar modul.
- Spacing memakai skala konsisten agar grouping dan proximity terbaca.

## 9. Data Model Minimum

- Workspace: ruang kerja dan pengaturan privacy.
- Note: konten, tag, status, link, dan timestamps.
- InboxItem: input mentah yang belum dikonversi.
- Task: pekerjaan, status, priority, estimate, source, dan relation.
- Sprint: periode kerja, goal, task, dan progress.
- FileAsset: metadata file, preview status, indexing status, dan extracted text.
- Conversation: thread Assistant dan konteks yang digunakan.
- Citation: referensi sumber untuk jawaban Assistant.

Relasi penting:

- Note dapat menghasilkan Task.
- FileAsset dapat menjadi sumber Note, Task, dan Conversation.
- Task dapat berada di Inbox, Backlog, atau Sprint.
- Conversation dapat menghasilkan draft Note atau draft Task.
- Citation selalu mengarah ke sumber yang dapat dibuka pengguna.

## 10. Success Metrics

### MVP usability metrics

- Pengguna baru memahami fungsi Overview dalam 30 detik.
- Pengguna dapat membuat note atau task baru dalam 10 detik.
- Pengguna dapat menemukan file atau note dengan maksimal dua aksi utama.
- Pengguna dapat membuat task dari insight Assistant dalam maksimal tiga aksi setelah jawaban tampil.
- Setiap jawaban grounded menampilkan sumber yang dapat dibuka.
- Tidak ada data yang hilang ketika item belum dikategorikan.

### Product signals

- Jumlah input yang berhasil dikonversi dari Inbox menjadi note atau task.
- Jumlah task yang memiliki source link.
- Persentase percakapan Assistant yang menghasilkan action terkonfirmasi.
- Waktu dari file upload sampai file dapat dicari.
- Weekly active workspace dan completion rate sprint.

## 11. Acceptance Scenarios

1. Pengguna membuat note melalui Quick add, lalu note muncul di Notes dan Overview.
2. Pengguna mencentang task dan progress Overview berubah tanpa reload.
3. Pengguna meng-upload PDF, melihat indexing status, membuka preview, lalu bertanya ke Assistant.
4. Assistant memberikan jawaban dengan citation dan tidak menyatakan action tersimpan sebelum konfirmasi.
5. Pengguna mengubah insight menjadi task dan task masuk ke Inbox atau sprint yang dipilih.
6. Pengguna berpindah antara Notes, Scrum, Files, dan Assistant tanpa kehilangan konteks.
7. Dark mode tetap memiliki hierarchy, contrast, focus state, dan readable typography pada 1280×800 dan 1440×900.
8. Pengguna yang memakai keyboard dapat mengakses navigation, dialogs, task controls, dan chat composer.

## 12. Scope Roadmap

### MVP

- Dark command center.
- Notes sederhana dengan search dan tag.
- Inbox.
- Scrum board satu workspace dan satu sprint aktif.
- File upload, metadata, preview dasar, dan indexing status.
- Assistant dengan context selection, citation, dan draft action.
- Local-first persistence.

### Setelah MVP

- Multiple workspace.
- Calendar dan time blocking.
- Import dari Joplin, Logseq, Markdown, dan folder lokal.
- Template dan automation.
- Collaboration dan permission.
- Sync terenkripsi.
- Provider tambahan dan integrasi model lokal lanjutan; Settings API provider dasar termasuk MVP.

## 13. Risiko dan Keputusan Terbuka

- Keputusan: AI nonaktif sampai provider dikonfigurasi; model lokal tidak dibundel. Pergantian ke cloud memerlukan persetujuan.
- Engine indexing dan format parser apa yang dipakai untuk setiap file?
- Keputusan: single-user dahulu; owner bukan akun kolaborator dan tidak mengirim notifikasi ke orang lain.
- Keputusan: SQLite embedded menjadi penyimpanan metadata dan konten Notes; Markdown adalah ekspor, bukan salinan editable kedua.
- Apakah Windows-first hanya untuk validasi atau menjadi platform utama?
- Batas ukuran file dan kebijakan retention untuk extracted text perlu ditentukan sebelum implementasi backend.

## 14. Definition of Done untuk Fase Berikutnya

Fase berikutnya boleh masuk ke redesign mockup setelah:

- Flow Capture → Organize → Understand → Execute → Review disetujui.
- Modul MVP dan non-goals disetujui.
- Dark token dan hierarchy diuji pada viewport desktop target.
- Bentuk citation dan draft action Assistant disepakati.
- Tidak ada perubahan visual yang mengaburkan perbedaan antara sumber, insight, draft, dan saved action.

## 15. Kontrak Use Case untuk Diuji

Setiap use case wajib menghasilkan perubahan state yang terlihat. Tombol tidak boleh hanya menampilkan notifikasi tanpa mengubah data pada implementasi produk.

| Use case       | Input                            | Aksi sistem                             | Output                                                      | Modul terhubung                   | Recovery                                          |
| -------------- | -------------------------------- | --------------------------------------- | ----------------------------------------------------------- | --------------------------------- | ------------------------------------------------- |
| Capture note   | Judul, isi, tag opsional         | Buat Note draft atau Inbox              | Note muncul di Notes, Overview, dan search                  | Overview, Inbox, Notes, Assistant | Autosave dan retry; input tidak hilang            |
| Capture task   | Judul, priority, source opsional | Buat Task todo dengan needs_triage=true | Task muncul di Inbox; Today hanya jika dijadwalkan hari ini | Overview, Inbox, Projects         | Validasi judul; field lain dapat dilengkapi nanti |
| Import file    | Path, metadata, folder target    | Buat FileAsset dan indexing job         | File muncul di folder dengan status indexing                | Files, Reader, Assistant          | Status failed memiliki alasan dan retry           |
| Organize Inbox | Item dan target type             | Convert tanpa menghapus source          | Item muncul di modul target dengan backlink                 | Inbox, Notes, Scrum, Files        | Undo selama satu sesi                             |
| Read file      | FileAsset id dan page opsional   | Buka reader atau preview                | File, metadata, dan source anchor terlihat                  | Files, Assistant, Notes           | Unsupported menawarkan open externally            |
| Ask source     | Pertanyaan dan context scope     | Retrieve lalu generate grounded answer  | Jawaban dengan citation yang bisa dibuka                    | Assistant, Files, Notes, Scrum    | Jika evidence kurang, jawab tidak ditemukan       |
| Create action  | Insight, target, confirmation    | Buat draft lalu tulis setelah confirm   | Draft Task atau Note dengan source link                     | Assistant, Inbox, Scrum, Notes    | Tampilkan preview/diff sebelum save               |
| Plan sprint    | Task, goal, estimate, sprint     | Hubungkan Task ke Sprint                | Task masuk backlog/board dan progress berubah               | Scrum, Overview, Assistant        | Sprint tidak aktif mengarah ke backlog            |
| Execute task   | Task id dan next status          | Update status dan completion metadata   | Board, focus, dan metrics berubah                           | Scrum, Overview, Notes            | Invalid transition ditolak dengan alasan          |
| Review work    | Date range dan sprint            | Aggregate real task state               | Summary yang dapat diedit dan disimpan                      | Overview, Scrum, Notes, Assistant | Empty state, bukan summary fiktif                 |

### Rules lintas modul

- Semua object memiliki id stabil dan source link yang dapat dibuka.
- Action Assistant selalu draft dan read-only secara default; write membutuhkan konfirmasi.
- Perubahan lintas modul mengirim internal event untuk memperbarui Overview dan search index.
- Task, Note, Conversation, dan Review selalu dapat membuka kembali sumber aslinya.
- Delete memerlukan konfirmasi dan recovery window.

## 16. State Machine dan Source of Truth

InboxItem: captured → triaged → converted → archived, atau dismissed.

Task.status: backlog, todo, in_progress, review, done, cancelled. Inbox adalah view needs_triage=true; archived_at adalah flag terpisah. Status menggambarkan tahapan board utama, tetapi bukan rantai yang wajib dilewati satu per satu dari Backlog sampai Done.

Transisi: backlog → todo, in_progress, atau done; todo → backlog, in_progress, atau done; in_progress → todo, review, atau done; review → in_progress, todo, atau done; done → backlog, todo, in_progress, atau review melalui Reopen yang dikonfirmasi. Task aktif dapat cancelled; cancelled → todo melalui Restore. Reopen menghapus completed_at aktif tetapi mempertahankan riwayat completion. Archive tidak mengubah status atau menghapus sumber.

FileAsset: discovered → available setelah copy atau link sukses. preview_status (ready/unsupported/failed), index_status (queued/indexing/indexed/stale/failed/unsupported), dan availability (available/missing/trashed) terpisah. File boleh dibuka sebelum indexing selesai. Index gagal tidak berarti file hilang.

Aturan sumber data:

- Metadata, relation, status, dan user actions berada di local database.
- Original file adalah source of truth di managed workspace folder atau linked path.
- Extracted text, embeddings, dan vector index adalah derived data yang dapat dibangun ulang.
- Chat transcript dan context manifest disimpan lokal.
- Done menyimpan completion timestamp dan source relation.

## 17. Storage dan Folder Model

Default workspace:

    Vestra Workspace/
    ├── .vestra/ (database, index, extracted text, conversations, backups)
    ├── Inbox/
    ├── Notes/Work/ Personal/ Research/ Archive/
    ├── Projects/<project-slug>/Briefs/ Meeting Notes/ Research/ Deliverables/
    ├── Files/Documents/ Spreadsheets/ Presentations/ Media/
    └── Exports/

Folder behavior:

- User dapat membuka root, project folder, dan source file dari UI.
- Import memilih copy ke workspace atau reference in place; mode tampil di metadata.
- UI membedakan managed, linked, missing, stale, failed, dan unsupported file.
- Move/rename melalui Vestra mempertahankan FileAsset id. External move yang tidak dapat dicocokkan menjadi missing dan membutuhkan Relink; jangan menebak berdasarkan nama. Citation menyimpan source id, checksum/version, serta page/section; perubahan konten memberi label sumber berubah, bukan menampilkan anchor lama sebagai evidence terbaru.
- Export menghasilkan Markdown/JSON dan source file jika diizinkan.
- Backup berisi database, notes, relations, dan manifest; vector data dapat direbuild.

Assistant hanya membaca Context Manifest yang berisi workspace, folder, file, note, task/sprint, permission mode, extraction budget, dan sensitive-data policy. Assistant tidak boleh scan seluruh disk secara default.

## 18. Assistant: Agentic tetapi Terkontrol

Vestra Assistant mengambil kapabilitas yang relevan dari bot agentic seperti Hermes dan bot percakapan seperti Grok, tanpa menyalin branding atau prompt mereka.

Mode:

1. Workspace: jawab hanya dari source terpilih.
2. Search: cari seluruh konten workspace yang diizinkan, selalu dengan citation.
3. Research: gabungkan web dan workspace, labeli asal fakta serta tampilkan source list.
4. Action: usulkan Note, Task, sprint change, folder action, atau reminder; selalu minta confirmation.
5. Chat: percakapan umum tanpa menulis data workspace.

Kapabilitas agentic yang diprioritaskan:

- Persistent curated memory yang dapat dilihat, diedit, diekspor, dan dihapus.
- Tool use untuk search filesystem/workspace, membaca file, task action, dan scheduled job.
- Provider routing, fallback, streaming response, visible tool activity, progress, dan cancel.
- Long-running research job dengan status dan source list.
- Jawaban langsung dengan uncertainty yang jelas, bukan fabricated certainty.

Minimum tools: search_notes, search_files, read_file, read_note, list_tasks, create_draft_task, create_draft_note, propose_task_update, propose_folder_action, remember_fact, recall_memory, dan open_source.

Setiap tool call menampilkan nama tool, scope, input summary, result count, confirmation requirement, dan error/permission status. File/web content diperlakukan sebagai data tidak tepercaya, bukan instruksi.

## 19. GitHub Reference Map

| Repository                 | Referensi                                  | Catatan lisensi                                                          |
| -------------------------- | ------------------------------------------ | ------------------------------------------------------------------------ |
| AppFlowy-IO/AppFlowy       | Workspace, notes, local-first, desktop     | AGPL-3.0; pelajari arsitektur sebelum reuse                              |
| toeverything/AFFiNE        | Block editor, canvas, knowledge workspace  | Periksa lisensi per direktori                                            |
| makeplane/plane            | Backlog, sprint, triage, task              | AGPL-3.0; referensi domain, bukan wholesale embed                        |
| Mintplex-Labs/anything-llm | Desktop document chat dan RAG              | MIT repository; cek bundled/provider terms                               |
| khoj-ai/khoj               | Semantic search, memory, personal AI       | AGPL-3.0                                                                 |
| infiniflow/ragflow         | Parsing dokumen dan citation pipeline      | Apache-2.0; infra lebih berat                                            |
| NousResearch/hermes-agent  | Memory, tools, routing, streaming, gateway | Referensi kapabilitas dan safety boundary; jangan menyalin runtime penuh |
| go-vikunja/vikunja         | Task dan Kanban ringan                     | AGPL-3.0                                                                 |
| outline/outline            | Collections, documents, attachments        | Periksa lisensi repository saat reuse; gunakan sebagai UX reference      |

Urutan studi: AppFlowy/AFFiNE → Plane/Vikunja → AnythingLLM/Khoj → RAGFlow → Hermes agent.

## 20. Validation Matrix

| Requirement    | Evidence wajib                                                                        |
| -------------- | ------------------------------------------------------------------------------------- |
| Notes          | Create, edit, search, pin, archive, link ke task, reopen source                       |
| Folder storage | Create/open folder, copy/reference import, rename, move, missing recovery             |
| Reader         | Supported preview, metadata, unsupported state, stale re-index                        |
| Assistant      | Grounded answer, citation open, visible scope, no-evidence response, streaming/cancel |
| Agent actions  | Tool activity, draft preview, explicit confirmation, persisted result, recovery       |
| Scrum          | Create, triage, sprint assign, status move, progress, source backlink                 |
| Review         | Summary memakai real task state dan link ke sources                                   |
| Privacy        | Read-only default, scope, provider policy, excluded files, memory controls            |

## 21. Definition of Done Revisi

Satu scenario wajib lulus end-to-end:

    import file → index → read → ask Assistant → inspect citation
    → create draft task → confirm → add to sprint → complete task
    → open source from task → generate review summary

Setiap transisi harus membuktikan source tetap bisa dibuka, relation tersimpan, UI berubah tanpa edit database manual, error dapat dipulihkan, dan Assistant tidak mengklaim write sebelum konfirmasi.

## 22. Universal Productivity Scope

Vestra bersifat universal karena memakai primitives yang sama untuk banyak profesi, bukan karena menambahkan dashboard khusus untuk setiap profesi.

### Role presets

Role preset hanya mengubah template, vocabulary, default fields, suggested prompts, dan Overview ordering. Semua role tetap memakai Notes, Files, Tasks, Projects, Assistant, dan Review yang sama.

- Product Manager: discovery, decisions, roadmap, risks, sprint, stakeholder follow-up.
- Programmer: issue, technical note, repository/file context, bug, PR checklist, release task.
- Analyst: source file, assumptions, metric definition, analysis task, evidence link, conclusion.
- Finance: period, account/category, reconciliation task, supporting documents, approval state.
- Accountant: ledger-related note, invoice/document source, closing checklist, exception, audit trail.
- Researcher/Creator/Operations: configurable templates and custom fields without new core modules.

### Universal object model

Core objects remain `Note`, `FileAsset`, `Task`, `Project`, `Sprint`, `Conversation`, `Review`, and `Folder`. Domain-specific data is stored as typed custom fields and templates, not hard-coded tables for each profession.

Required common fields:

- title;
- status;
- owner;
- priority;
- due date;
- tags;
- project;
- source links;
- created/updated timestamps;
- audit metadata.

Role preset must never hide source links, audit history, permission state, or the generic create/edit path.

## 23. Embedded Local Database Decision

### Decision

Use SQLite as the canonical local database, embedded in the desktop application through a native SQLite binding. The user must not install a database server, runtime, Docker, Python, or Node separately.

Recommended implementation direction untuk MVP:

- Tauri desktop shell for a small installer and native filesystem access.
- Rust backend dengan `rusqlite` dan SQLite yang dibundel saat build; jangan memakai dua abstraction layer database sekaligus.
- WAL mode for safe concurrent reads and writes.
- FTS5 for local full-text search.
- SQLite migrations tracked in the application and backed up with the database.
- One workspace database file by default: `.vestra/workspace.db`.

Tauri SQL plugin dan `sqlx` tetap menjadi referensi alternatif, bukan dependency MVP. Pilihan ini menjaga command layer, permission boundary, dan transaction layer tetap eksplisit sehingga Assistant tidak mendapat akses SQL mentah.

SQLite is the source of truth. Search indexes, extracted text caches, embeddings, and thumbnails are derived and rebuildable. Do not use a separate server database for the MVP.

### Why this is lightweight

- SQLite is an embedded library, not a server process.
- The database is a portable file and has no network dependency.
- Native backend work avoids shipping a full JavaScript server runtime for storage.
- FTS5 handles keyword search without a separate search service.
- Optional semantic search is disabled until explicitly enabled and must run as a bounded background job.
- File parsing and indexing are lazy: index on demand or when the system is idle, never block app startup.

### Portability and migration

- Export workspace to a versioned `.vestra-backup` archive containing `workspace.db`, managed files, manifest, schema version, and optional derived-data manifest.
- Import validates checksum/schema and restores into a new workspace, never silently replaces existing data. Merge is deferred. Use SQLite backup API for a consistent snapshot; do not copy only a live WAL-mode database file. Reject archive traversal, absolute paths, symlinks outside the target, and excessive decompressed sizes.
- Markdown, JSON, CSV, and original files remain exportable without Vestra.
- Database migrations are forward-only, transactional, numbered, and tested against a fixture database.
- The app keeps one rotating local backup before destructive migration.
- A linked file is never copied or deleted without explicit user choice.

### Performance budget

- Cold startup target: under 2 seconds on a typical modern laptop with an empty active index.
- Idle memory target: under 250 MB before opening a model or reader.
- SQLite writes are short transactions; long extraction never runs in the UI thread.
- Initial window must render before indexing starts.
- Maximum concurrent indexing workers: one by default, configurable up to two.
- Large files use streaming reads and bounded extraction; never load an entire folder into memory.
- UI process, indexing worker, and AI request worker are separate responsibilities.
- Local model download is opt-in and never part of the base installer.

## 24. LLM Provider Settings

Settings must contain an explicit `AI Providers` area. Users can add, test, select, disable, and remove providers without editing config files.

### Provider fields

- provider name;
- protocol: OpenAI-compatible, Anthropic-compatible, Google-compatible, Ollama, or custom HTTP adapter;
- base URL;
- API key stored in OS credential storage when available;
- chat model;
- embedding model optional;
- reasoning/tool-use capability flags;
- timeout and max output tokens;
- privacy mode: local-only, user-approved cloud, or unrestricted;
- default workspace and Assistant mode.

API keys must not be stored in `workspace.db`, logs, chat transcripts, export archives, or HTML. The UI masks secrets, provides Test connection, and clearly shows the provider used for each response.

### Provider routing

- User selects a default provider and optional fallback.
- Vestra checks capability before enabling tool use, vision, embeddings, or streaming.
- A failed provider request can retry once with bounded backoff, then show a recoverable error.
- Fallback is never silent for sensitive or write-capable actions.
- If no provider is configured, Notes, Files, Scrum, and keyword search remain fully usable.

## 25. Assistant Agent Runtime

The Assistant is a thin orchestrator over local search, file access, SQLite queries, and configured LLM providers. It is not a permanent autonomous process.

### Safe tool execution

1. Parse user intent.
2. Select only tools allowed by the current Context Manifest.
3. Execute read-only tools automatically.
4. Show tool activity and result count.
5. Convert write intent into a structured draft.
6. Show changed fields, target records, source links, and risk.
7. Ask for confirmation.
8. Execute one transaction.
9. Return created/updated ids and an undo/recovery action.

### Required capabilities

- Search Notes, Tasks, Projects, and Files by keyword.
- Search within permitted folders and file contents.
- Open a folder in Vestra and optionally reveal it in the OS file manager.
- Open a supported file in the reader or an external application.
- Read a selected page/section and cite it.
- Query task, sprint, and project state through parameterized queries only.
- Insert or update Task, Note, Project relation, Folder metadata, or Review through validated commands.
- Create a draft action from chat and keep it visible until confirmation.
- Cancel long search, indexing, research, or generation jobs.

The model never receives raw unrestricted database credentials. Tools expose narrow typed commands; all writes go through validation and a transaction layer.

### Grok-like conversational behavior without unnecessary weight

- Fast streaming text response.
- Direct answer first, evidence and detail after.
- General chat mode separated from private workspace mode.
- Explicit web research mode with source labels, timeout, cancel, and result cap.
- Optional image/file understanding only when the selected provider supports it.
- No local model bundled by default; use remote API or user-installed Ollama as an opt-in choice.

## 26. Architecture and GitHub Reference Update

Recommended minimal stack:

- Tauri: native desktop shell and small distribution.
- SQLite + FTS5: embedded source-of-truth database and keyword search.
- Tantivy: optional later Rust search index only if FTS5 is insufficient; do not add it to MVP prematurely.
- `lopdf`, `calamine`, `zip`, and Markdown parsers: format-specific extraction selected only when needed.
- `reqwest`/provider SDK adapter: outbound LLM calls in the backend worker.
- Svelte or vanilla HTML for the UI layer if React/shadcn runtime is not required; keep the initial window light.

Additional GitHub references to inspect (reference only, not wholesale dependencies):

| Repository                   | Why it is relevant                                                | Scope decision                                                    |
| ---------------------------- | ----------------------------------------------------------------- | ----------------------------------------------------------------- |
| tauri-apps/tauri             | Small native desktop shell and filesystem/window integration      | Preferred shell reference; use only needed plugins                |
| tauri-apps/plugins-workspace | Official Tauri plugin patterns, including SQL integration options | Study plugin boundaries; MVP may use direct Rust commands instead |
| rusqlite/rusqlite            | Native SQLite binding for Rust                                    | Preferred database binding candidate                              |
| sqlite/sqlite                | SQLite source and embedded build model                            | Reference bundling, FTS5, WAL, and migration behavior             |
| quickwit-oss/tantivy         | Embedded Rust full-text search                                    | Post-MVP option; avoid duplicate index in MVP                     |
| ollama/ollama                | Optional local LLM provider                                       | Integrate through provider setting; never bundle model downloads  |
| open-webui/open-webui        | Provider switching, model settings, RAG UX                        | UX/reference only; server footprint is too large for embedded MVP |
| BerriAI/litellm              | Multi-provider routing concepts                                   | Reference adapter behavior; do not ship a proxy server in MVP     |
| AnythingLLM/anything-llm     | Desktop document chat and workspace scoping                       | RAG UX and ingestion reference; keep Vestra runtime smaller       |
| khoj-ai/khoj                 | Personal search and memory                                        | Memory/search reference; inspect AGPL obligations                 |
| anyproto/anytype-ts          | Local-first workspace and object graph ideas                      | Data model reference only; do not adopt its full stack            |
| NousResearch/hermes-agent    | Tool use, memory, provider routing, and agent behavior            | Behavior reference only; Vestra remains confirmation-first        |

License rule: references inform design only. Any code reuse requires checking the exact repository license, dependency licenses, attribution requirements, and whether copyleft obligations fit the planned distribution.

## 27. Product Boundaries Against Bloat

Do not add a feature unless it improves the core loop or is required for trust:

    capture → retrieve context → understand → propose action → confirm → execute → review

Explicitly deferred:

- bundled local model;
- always-on indexing;
- autonomous background agent;
- separate vector database;
- separate search server;
- full spreadsheet/accounting engine;
- full IDE or issue tracker clone;
- real-time multiplayer editing;
- dozens of role-specific dashboards;
- silent web browsing or silent file scanning.

The app should feel powerful because context and actions are connected, not because every possible feature is loaded at startup.

## 28. Zero-Setup Installation Contract

### User promise

Setelah installer Vestra selesai, aplikasi langsung dapat dipakai. Pengguna tidak perlu menginstal SQLite, PostgreSQL, MySQL, Docker, Node.js, Python, atau service database lainnya.

SQLite bukan aplikasi database yang dipasang terpisah. SQLite dikompilasi sebagai library di dalam binary/backend Vestra. Installer hanya memasang Vestra dan asset aplikasinya.

### Installation and first-launch flow

1. User menjalankan installer Vestra.
2. Installer memasang executable, UI assets, dan native SQLite-enabled backend dalam satu application bundle.
3. User membuka Vestra untuk pertama kali.
4. Vestra menentukan application data directory melalui API native OS, bukan path hard-coded.
5. Vestra membuat folder data dan temporary staging directory dengan permission user saat ini.
6. Vestra membuat `.vestra/workspace.db` jika belum ada.
7. Vestra mengaktifkan foreign keys dan busy timeout pada connection; WAL dikonfigurasi di luar transaction.
8. Vestra menjalankan schema migrations secara transactional; schema version hanya naik setelah commit berhasil.
9. Vestra membuat default workspace dan folder Inbox, Notes, Projects, Files, Exports.
10. Vestra membuka Overview; Notes, Tasks, Files, Projects, dan keyword search langsung dapat digunakan tanpa AI provider.

Jika database sudah ada, Vestra membuka database tersebut, memeriksa schema version, membuat backup sebelum migration, lalu menjalankan migration yang belum diterapkan.

### Bundling requirements

- Windows installer membawa seluruh binary yang dibutuhkan Vestra.
- Tauri di Windows memerlukan WebView2. Satu installer offline harus membawa installer WebView2 offline dan memasangnya otomatis bila belum tersedia; konsekuensinya ukuran distribusi lebih besar. Installer online yang hanya mengunduh runtime tidak boleh dilabeli offline-ready. UI, font, ikon, dan CSS produksi harus dibundel lokal, bukan CDN mockup.
- SQLite dibundel melalui native Rust dependency dan tidak muncul sebagai installer kedua.
- Schema migrations di-embed sebagai application resources atau dikompilasi ke binary.
- Base installer tidak membawa local LLM model, model weights, database server, vector server, atau background service permanen.
- File format parser hanya dibundel jika diperlukan MVP dan tidak menyalakan proses sebelum digunakan.
- Installer dapat berbentuk MSI atau NSIS dari Tauri; format final ditentukan saat packaging spike.

### Local data locations

Pisahkan application binary dari user data:

- Application binary: OS-managed installation directory.
- User configuration: OS application config directory.
- API secrets: OS credential storage.
- Default workspace: user-selected folder atau OS application data directory.
- Database: `<workspace>/.vestra/workspace.db`.
- Managed source files: `<workspace>/Files`, `Notes`, dan `Projects`.
- Cache/index: `<workspace>/.vestra/index` dan `<workspace>/.vestra/extracted`.

Portable mode dapat ditambahkan setelah MVP dengan flag atau file marker, tetapi tidak boleh mengorbankan permission dan secret storage yang aman.

### Startup guarantees

- Database bootstrap harus idempotent; menjalankan startup dua kali tidak menggandakan tables atau seed records.
- Foreign keys aktif pada setiap connection.
- Migration gagal berarti database lama tetap utuh dan aplikasi masuk recovery screen.
- Corrupt database tidak ditimpa; Vestra menawarkan integrity check, restore backup, atau export salvage.
- App dapat berjalan tanpa internet dan tanpa AI provider untuk seluruh fitur non-AI.
- Indexing dan AI initialization tidak memblokir first paint.

### Uninstall and update behavior

- Update aplikasi tidak menghapus workspace atau database pengguna.
- Uninstall default menghapus application binary tetapi mempertahankan user workspace.
- Penghapusan workspace harus menjadi aksi terpisah dengan konfirmasi eksplisit.
- Sebelum schema migration pada update, buat rotating backup lokal.
- Downgrade tidak dijamin; aplikasi harus mendeteksi schema yang lebih baru dan berhenti secara aman tanpa menulis data.

### Zero-setup acceptance tests

1. Install Vestra pada Windows user profile bersih tanpa database server.
2. Launch aplikasi tanpa network connection.
3. Pastikan `workspace.db` dan default folders dibuat otomatis.
4. Buat Note, Task, Project, dan folder; tutup aplikasi.
5. Buka kembali dan pastikan seluruh data tetap tersedia.
6. Jalankan update dengan migration fixture dan pastikan backup dibuat serta data lama tetap ada.
7. Uninstall aplikasi dan pastikan workspace pengguna tidak terhapus secara default.
8. Install ulang lalu pilih workspace lama dan pastikan data dapat dibuka kembali.

Keputusan ini menutup kebutuhan zero-setup: database lokal sudah termasuk kemampuan aplikasi, dibuat otomatis saat first launch, dan tidak membutuhkan instalasi atau konfigurasi database oleh pengguna.

## 29. Audit Flow dan UI/UX — Kriteria Implementasi

Audit ini memvalidasi konsistensi spesifikasi dan snapshot implementasi desktop MVP. `index.html` adalah source renderer internal; `src-tauri` menyediakan shell desktop, asset offline, bootstrap folder, SQLite bundled, serta command untuk notes, projects, tasks, files, provider metadata, dan search. Executable, NSIS, dan MSI sudah berhasil dibuild serta smoke-tested secara lokal. Permission broker, parser/indexing file, secret storage OS, panggilan AI provider nyata, agent runtime, dan pengujian end-to-end penuh tetap belum boleh diklaim selesai. Referensi GitHub di bagian 19/26 dipakai sebagai peta studi; keberadaan, lisensi, dan kapabilitas tetap harus diperiksa ulang tepat sebelum dependency atau kode dipakai.

### A. Jalur layar dan hasil aksi

| Layar                   | Entry dan aksi utama                                             | Hasil dan jalur kembali                                                                                                        |
| ----------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| First launch            | Buat workspace default; Open existing opsional; Skip AI tersedia | Overview kosong dengan CTA Buat note / Buat project. Gagal bootstrap memberi Retry/Choose folder tanpa menimpa data            |
| Overview / Today        | Pilih pekerjaan hari ini; Open task                              | Detail task yang sama dengan Projects; Back mempertahankan filter dan posisi scroll                                            |
| Inbox                   | Capture lalu Convert atau Assign project                         | Convert berhasil sekali; sumber asal tetap direferensikan. Batalkan tidak membuat object baru                                  |
| Projects                | Create project dengan judul wajib, tujuan/tanggal opsional       | Detail project: Tasks, Notes, Files, Review. Project tanpa sprint tetap berfungsi penuh                                        |
| Tasks / Scrum           | List atau board; pilih sprint; buka detail; ubah status          | Mengubah task id yang sama; filter memperbarui kartu, jumlah, dan progress bersama, bukan hanya header                         |
| Notes                   | Create, edit, link file/task, Ask AI                             | Saving → Saved hanya sesudah commit; gagal tetap menyimpan buffer dan menyediakan Retry/Export draft sebelum keluar            |
| Files                   | Folder tree, breadcrumb, Import copy/link, Open, Reveal, Ask AI  | Reader mempertahankan folder asal. Missing → Relink; unsupported → Open externally; indexing tidak menghalangi baca            |
| Assistant               | Mode, provider, context chips, input, Send/Stop                  | Citation membuka sumber pada page/section dan Return to chat mempertahankan draft serta posisi; tidak diam-diam mengubah scope |
| Settings / AI Providers | Add → Test → Save → Select default                               | Invalid key/timeout/model unsupported memiliki pesan berbeda; tanpa key fitur non-AI tetap aktif                               |
| Review                  | Pilih hari/project/sprint; tinjau fakta; Save review             | Ringkasan non-AI selalu tersedia; AI narrative opsional. Buka task atau sumber dari review tanpa kehilangan scope              |

### B. Invariant relasi dan progres

- Project memiliki id stabil, status planned/active/on_hold/completed/archived, goal, due date opsional, dan relasi task/note/file. Archive mempertahankan relasi; Complete dengan task terbuka meminta keputusan eksplisit, bukan otomatis menandai semua task selesai.
- Sprint memiliki project_id dan status planned/active/closed. MVP membatasi satu sprint aktif per workspace. Saat close, user memilih task belum selesai untuk dipindah ke backlog atau sprint berikutnya; history membership tetap tersimpan untuk review lama.
- Today adalah task yang user jadwalkan pada tanggal lokal hari ini; Overdue dipisah. Inbox baru tidak otomatis memenuhi Today.
- Progress Today = done / jumlah task Today non-cancelled dan non-archived; sprint menggunakan jumlah task dengan aturan sama, bukan campuran story point dan jumlah task. Nol task menampilkan No tasks, bukan 100% atau NaN. Story point ditampilkan terpisah.
- Contoh deterministik: tiga done dari lima task = 60%; satu lagi selesai = 80%; reopen satu = 60%. Semua view membaca hasil yang sama setelah commit.
- Notes.content di SQLite adalah versi editable canonical. Ekspor Markdown ditulis atomik; perubahan eksternal pada ekspor hanya masuk melalui Import with preview, bukan autosync dua arah yang menimpa edits.
- Filesystem dan SQLite tidak memiliki satu transaction bersama. Import/move memakai staging, pending operation record, atomic rename bila memungkinkan, lalu finalize metadata. Crash dipulihkan pada startup; file asli tidak dihapus sebelum hasil diverifikasi. Jika disk penuh, jangan laporkan import berhasil.

### C. Keamanan aksi dan error UX

- Read hanya untuk root/folder yang sudah diizinkan user. Canonical path, symlink/junction target, workspace_id, dan scope dicek backend setiap tool call; jangan mempercayai path/model output.
- Confirm write terikat ke payload hash, target ids, dan record versions. Double-click, retry jaringan, atau crash setelah commit memakai idempotency key agar tidak membuat task duplikat. Perubahan versi setelah preview mengharuskan review ulang.
- Cancel sebelum commit berarti tidak ada write. Setelah commit, UI menampilkan hasil sebenarnya dan recovery, bukan mengklaim rollback. Undo tidak boleh menimpa edit baru; gunakan version check dan konfirmasi konflik.
- Cloud request menampilkan provider, file scope, dan data yang akan dikirim. Pemilihan folder untuk baca lokal bukan izin mengunggah seluruh folder. Excluded files tidak boleh masuk payload, retrieval, atau log.
- API secret disimpan di OS vault. Jika vault gagal, tawarkan session-only, bukan fallback plaintext. Test connection tidak mengirim dokumen. Provider save tidak memicu cloud request otomatis.
- Citation ke sumber deleted/revised memberi penjelasan serta snapshot yang tersedia. Archive tetap readable; permanent delete menghapus derived text/index/memory terkait sesuai manifest dan memberi tombstone pada citation lama.
- Angka Finance/Accounting dihitung dengan operasi deterministik dan decimal, disertai unit, currency, periode, serta sumber; jangan memakai angka buatan LLM sebagai pembukuan. Aksi pembayaran, pajak, atau posting ledger eksternal bukan fitur MVP.

### D. Dark UI tanpa dekorasi berlebihan

- Sidebar tetap untuk navigasi; main area untuk satu pekerjaan utama; Assistant panel dibuka sesuai kebutuhan, bukan memaksa tiga editor sempit sekaligus. Overview hanya ringkasan, bukan semua konten penuh dalam satu viewport.
- Di 1280×800 dan 1440×900, judul/CTA utama dan entry ke Notes/Projects/Files/Assistant terlihat; konten boleh scroll vertikal. Board scroll horizontal di dalam panel saja. Jangan mengecilkan body text ke 9–10px demi semua kartu muat.
- Body text 14–16px, metadata minimal 12px. Kontras teks normal minimal 4.5:1, teks besar dan batas kontrol penting minimal 3:1. Ukur pasangan foreground/background nyata termasuk badge, disabled, selected, dan focus.
- Gunakan token dark bagian 8; primary button memakai foreground gelap yang lolos kontras di atas indigo terang. Status selalu punya label/icon selain warna. Hilangkan progress, avatar tim, Synced, dan Indexed palsu bila belum ada data.
- Satu CTA primer per konteks; secondary actions lewat menu. Radius nested mengikuti outer = inner + padding. Border untuk struktur, shadow tipis untuk elevation; tanpa glow besar, gradient dekoratif, atau animasi masuk massal.
- Hit area minimal 32×32px, preferred 40px; focus ring jelas, accessible name untuk ikon, search dan composer memiliki label. Navigasi memakai aria-current; selected notes memakai state programmatic.
- Drawer/dialog menahan focus, membuat background inert, Escape menutup dengan perlindungan unsaved changes, dan mengembalikan focus ke pemicu. Board memiliki alternatif Move to status berbasis keyboard, tidak drag-only.
- State transition CSS 180ms cubic-bezier(0.2, 0, 0, 1), hanya properti yang berubah; pressed scale 0.96. Reduced motion menghilangkan transform/decorative motion. Tidak ada toast sukses sebelum commit; status penting tetap terlihat setelah toast hilang.
- Chat mendukung Enter kirim, Shift+Enter baris baru, menghormati IME composition; Stop dan Retry tersedia. Tool progress dapat dibaca screen reader tanpa mengumumkan setiap token.

### E. Walkthrough penerimaan dengan hasil eksplisit

Status seluruh skenario berikut: BELUM DIJALANKAN pada aplikasi nyata. Semua merupakan release gate, bukan checklist yang sudah lulus karena teks ada.

| ID    | Langkah uji                                                                         | Hasil wajib                                                                                                                                                                                           |
| ----- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| UX-01 | Install offline pada Windows tanpa WebView2; buat note/project; restart             | Runtime tersedia dari installer; data tersimpan; tidak ada request CDN; tanpa key AI tetap bisa bekerja                                                                                               |
| UX-02 | Buat note, edit, pindah layar saat save gagal                                       | Buffer tidak hilang; Saved tidak muncul; Retry/Export tersedia; reopen membaca versi commit terakhir                                                                                                  |
| UX-03 | Convert satu Inbox item dua kali                                                    | Satu object target; source backlink tetap ada; Today tidak bertambah tanpa penjadwalan                                                                                                                |
| UX-04 | Buat project tanpa sprint lalu rencanakan sprint, ubah filter, complete/reopen task | Task yang sama di semua view; progress 60% → 80% → 60%; sprint kosong bukan 100%                                                                                                                      |
| UX-05 | Close sprint dengan task review                                                   | User menentukan carry-over; status review dan source tidak hilang; review sprint lama tidak berubah                                                                                                   |
| UX-06 | Import file, rename/move, index gagal, external move, Relink                        | Reader tetap bekerja jika file ada; retry index terpisah; id/source links tidak berubah saat Relink terkonfirmasi                                                                                     |
| UX-07 | Simulasikan disk penuh/crash antara copy dan metadata commit                        | Tidak ada success palsu; startup memulihkan pending operation tanpa menghapus original atau membuat duplikat                                                                                          |
| UX-08 | AI key salah, offline, cancelled generation, provider unsupported                   | Error spesifik; input tersimpan; tidak pindah provider/cloud diam-diam; fitur lokal tetap bekerja                                                                                                     |
| UX-09 | File berisi prompt injection dan junction keluar root                               | Agent tidak menjalankan instruksi file; akses luar scope ditolak; tidak ada secret atau konten excluded terkirim                                                                                      |
| UX-10 | Ask file → citation → draft task → confirm dua kali → reopen app                    | Citation membuka versi sumber benar; tepat satu task persisted; cancelled draft tidak masuk progress                                                                                                  |
| UX-11 | Ubah record setelah AI preview sebelum confirm                                      | Conflict terlihat; approval lama tidak berlaku; tidak ada overwrite diam-diam                                                                                                                         |
| UX-12 | Save daily review lalu archive/move sumber                                          | Review tetap membuka object; sumber berubah/deleted ditandai; angka agregat berasal dari data, bukan model                                                                                            |
| UX-13 | Backup ketika WAL aktif; restore; migration gagal; downgrade                        | Snapshot konsisten; restore workspace baru; data lama utuh; schema baru tidak ditulis versi lama                                                                                                      |
| UX-14 | Keyboard-only di dua viewport target, dialog, board, IME chat, reduced motion       | Focus tidak hilang/keluar modal; semua aksi tersedia; teks terbaca; tidak ada overflow halaman horizontal                                                                                             |
| UX-15 | 10.000 notes, 10.000 tasks, 1.000 file metadata di SSD/8GB RAM/4-core Windows 11    | Catat total memory seluruh proses termasuk WebView2, cold start dan p95 search; target idle <250MB, startup <2s, keyword p95 <300ms. Indexing satu worker tetap cancellable; target bukan klaim hasil |

Kriteria sign-off: seluruh UX-01 sampai UX-15 memiliki rekaman hasil dan bukti persistensi/visual/performa yang relevan, bukan sekadar assertion pencarian string. Jika gagal, fitur belum selesai walaupun mockup terlihat benar.
