# Vestra Productivity

Vestra adalah workspace produktivitas desktop local-first untuk notes, project tracking, files, assistant, dan pencarian web — sekarang dengan notch bergaya Dynamic Island di tengah atas layar.

## Tech stack

| Layer        | Teknologi                                         |
| ------------ | ------------------------------------------------- |
| Runtime      | Tauri 2                                           |
| Backend      | Rust + `rusqlite` (SQLite bundled)                |
| UI           | React 18 + TypeScript strict                      |
| Build        | Vite 8 + Bun                                      |
| Styling      | Tailwind CSS v4 + shadcn/ui (Radix)               |
| State        | TanStack Query (data server) + Zustand (state UI) |
| Routing      | React Router 6                                    |
| Validasi IPC | zod di boundary, `snake_case` → `camelCase`       |
| Test         | Vitest + jsdom                                    |

Renderer lama (`legacy/`) masih tersimpan sebagai referensi dan masih bisa dijalankan, tetapi **bukan** default. Build produksi tidak menyentuhnya.

## Prerequisites (Windows)

- Bun 1.3+
- Rust stable melalui `rustup`
- Visual Studio Build Tools dengan workload _Desktop development with C++_ dan Windows SDK
- WebView2 Runtime

## Commands

```powershell
bun install
bun run dev          # app desktop + HMR
bun run build        # installer NSIS + MSI
bun run build:web    # renderer saja
bun run typecheck
bun run test
```

Cadangan legacy (tidak dipakai build produksi):

```powershell
bun run legacy:dev
bun run legacy:build
```

## Notch (Dynamic Island)

Jendela kedua bernama `notch` dibuat di Rust saat `setup()`:

- 420×46 px, transparan, tanpa dekorasi, always-on-top, tidak muncul di taskbar
- diposisikan tengah-atas monitor aktif
- membesar ke 420×312 px saat kursor masuk, mengecil saat keluar
- tombol `Notch` di topbar menyembunyikan/menampilkan

Isi panel: now-playing + kontrol playback, dan pencarian workspace. Klik hasil pencarian akan memunculkan jendela utama di halaman terkait (lewat event `vestra:navigate`).

## Spotify

Integrasi memakai **Windows SMTC** (`GlobalSystemMediaTransportControlsSessionManager`), bukan Spotify Web API:

- tidak perlu login, OAuth, atau API key
- membaca judul, artis, album, posisi, dan durasi
- kontrol `play` / `pause` / `toggle` / `next` / `previous`
- polling 3 detik karena SMTC tidak menyediakan event push sederhana

Semua pemutar yang mendukung SMTC (Spotify, browser, Groove) akan terbaca; aplikasi tidak mengklaim khusus Spotify.

## Pencarian web & GitHub

Halaman **Discover** punya dua tab:

- **Web** — Brave Search (`search.brave.com`). Pemilihan ini sadar: `html.duckduckgo.com` dan `lite.duckduckgo.com` mengembalikan HTTP 000 di jaringan pengembangan, Mojeek menampilkan captcha, dan Ecosia 403.
- **GitHub** — `https://api.github.com/search/repositories`, diurutkan bintang. Tanpa token, batasnya 10 permintaan/menit.

Hasil dibuka di browser default lewat perintah `open_external`. Pencarian workspace tetap terpisah dan lokal.

## Local data

Backend Rust membuat SQLite bundled di app data Windows pada `workspace/.vestra/workspace.db` dan menyiapkan folder `Notes`, `Projects`, `Files`, serta `Exports`. SQLite tidak perlu di-install terpisah.

Di halaman Settings: kartu `Workspace` menampilkan root, path database, versi skema, dan status provider. `Export backup SQLite` membuat snapshot konsisten lewat SQLite Backup API dan memeriksa `integrity_check`. `Export workspace copy` membuat folder workspace mandiri berisi snapshot, `manifest.json`, dan file managed beserta SHA-256. `Restore snapshot` memvalidasi snapshot lalu memulihkannya ke folder `Restored-<timestamp>` tanpa menimpa workspace aktif.

## Struktur folder

```
index.html            # entry Vite (main window)
notch.html            # entry Vite (notch window)
src/renderer/         # React: app, pages, components, hooks, lib/ipc, stores, styles
src-tauri/src/        # lib.rs (commands + DB) + integrations.rs (SMTC, search)
src-tauri/capabilities/default.json
legacy/               # renderer lama, hanya untuk fallback
tests/unit/           # Vitest
tools/                # run-tauri, prepare-web, cargo (VsDevCmd wrapper)
```

## Scope

Sudah tersedia: bootstrap/migrasi SQLite, CRUD notes, task status + sprint assignment, board Scrum, Inbox triage dengan pemilih project/sprint, Archive + restore, import/preview/open file, export snapshot & workspace copy, restore terisolasi, assistant dengan grounding `search_workspace`, provider AI opsional (key hanya di memori), notch + media control, web search, dan GitHub search.

Belum tersedia: streaming provider, OS credential vault untuk API key, indexing isi file, native reader penuh, dan confirmation-first agent runtime.

## Build output

- `src-tauri/target/release/vestra.exe`
- `src-tauri/target/release/bundle/nsis/Vestra_0.3.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/Vestra_0.3.0_x64_en-US.msi`
