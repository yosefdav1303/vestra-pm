# Rencana Migrasi Tech Stack — Vestra ke Pola Termul

**Status:** rencana, belum dieksekusi
**Tanggal:** 11 November 2026
**Dasar:** `package.json` + `README.md` repo [gnoviawan/termul](https://github.com/gnoviawan/termul) (v0.4.60), dan kode Vestra saat ini (`index.html`, `desktop-runtime.js`, `src-tauri/src/lib.rs`)

---

## 0. Ringkasan

Vestra sekarang: **Tauri 2 + Rust + SQLite + vanilla JS satu file** (`desktop-runtime.js` 1.293 baris) dengan HTML 72 KB yang menampung semua layar.

Target: **Tauri 2 + Rust + SQLite (tetap) + React 18 + TypeScript + Vite + Tailwind v4 + shadcn/ui + Zustand + TanStack Query + React Router**, dengan Biome, Vitest, dan Playwright.

Perubahan besar bukan di backend, tetapi di renderer. Backend Rust/SQLite dipertahankan karena sudah benar untuk data relasional — Termul memakai `plugin-store` karena datanya konfigurasi, bukan relasi.

| Keputusan       | Pilihan                                      | Alasan                                                                                                             |
| --------------- | -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Backend         | **Tetap Rust + rusqlite**                    | Data Vestra relasional (notes↔tasks↔sprints). Sudah ada migrasi, backup, dan test. Rewrite = risiko tanpa manfaat. |
| Strategi        | **Strangler, parity per modul**              | Legacy tetap bisa dijalankan sampai React mencapai parity. Tidak ada momen "app mati 2 minggu".                    |
| Bahasa          | **TypeScript strict**                        | Boundary IPC jadi aman; sekarang semuanya `any` implisit.                                                          |
| Build           | **Vite** (ganti esbuild+tailwind CLI manual) | HMR, code splitting, env, plugin ecosystem.                                                                        |
| Package manager | **Bun** (sudah terpasang 1.3.5)              | Sama seperti Termul. npm tetap jalan sebagai fallback.                                                             |
| Styling         | **Tailwind v4 + shadcn/ui (Radix)**          | Komponen aksesibel, bukan div ajaib.                                                                               |
| Data fetching   | **TanStack Query di atas `invoke`**          | Cache, invalidasi, loading/error state konsisten.                                                                  |
| UI state        | **Zustand**                                  | Hanya untuk state yang bukan milik server.                                                                         |
| Navigasi        | **React Router**                             | Mengganti trik `display:none` + panel overlay. Ini perbaikan arsitektur, bukan sekadar ganti library.              |
| Lint/format     | **Biome**                                    | Satu tool, cepat, tanpa konfigurasi ESLint+Prettier.                                                               |

**Yang TIDAK diambil dari Termul:** xterm/PTY, SSH/SFTP, panel Git, worktree, embedded browser, agent ACP, remote access/PWA server, FigCraft canvas. Semua itu tidak relevan dengan produk Vestra dan hanya akan menambah bobot.

---

## 1. Stack: sekarang vs target

| Layer           | Sekarang                                                           | Target                                |
| --------------- | ------------------------------------------------------------------ | ------------------------------------- |
| Runtime         | Tauri 2                                                            | Tauri 2 (tidak berubah)               |
| Backend         | Rust, 1 file `lib.rs` 1.577 baris                                  | Rust, dipecah per domain              |
| Database        | SQLite via `rusqlite` (bundled)                                    | Sama                                  |
| UI              | HTML statis + DOM manipulation manual                              | React 18 + TypeScript                 |
| Build           | `prepare-web.mjs` (Tailwind CLI + esbuild lucide + replace string) | Vite 8                                |
| Styling         | Tailwind 3 + CSS custom props                                      | Tailwind 4 + shadcn/ui                |
| State           | global `window.vestraDesktop.state`                                | TanStack Query + Zustand              |
| Routing         | sembunyikan section, panel overlay                                 | React Router                          |
| Ikon            | `lucide` UMD bundle                                                | `lucide-react`                        |
| Toast           | fungsi `showToast` manual                                          | `sonner`                              |
| Font            | Google Fonts CDN (diblokir CSP → fallback)                         | `@fontsource-variable` (offline)      |
| Test            | `check-ui.mjs` (cek string)                                        | Vitest + Testing Library + Playwright |
| Lint            | tidak ada                                                          | Biome                                 |
| Package manager | npm                                                                | Bun                                   |

Catatan font: CSP `default-src 'self'` membuat `fonts.googleapis.com` gagal dimuat, jadi aplikasi sekarang diam-diam memakai font fallback. Di target, font di-bundle lokal.

---

## 2. Prinsip migrasi

1. **Backend adalah kontrak.** Perintah `invoke` yang sudah ada tidak diubah namanya. Kalau butuh field/command baru, tambah — jangan rename.
2. **Parity dulu, fitur baru belakangan.** Migrasi tidak boleh mencampur "pindah stack" dengan "menambah fitur". Gap yang ditemukan di `FLOW.md` §11 dicatat, dikerjakan setelah cutover.
3. **Satu modul harus lulus gate sebelum modul berikutnya dimulai.** Gate = checklist parity + test.
4. **Legacy tetap hijau.** Sampai cutover, `npm run desktop:dev` harus tetap membangun app yang bisa dipakai.
5. **Tidak ada data user yang hilang.** Skema SQLite tidak berubah. Kalau perlu kolom baru, lewat migrasi berversi yang sudah ada.
6. **Satu arah, bukan dua arah.** Setelah sebuah modul pindah ke React, jangan tambah fitur ke versi legacy-nya.

---

## 3. Arsitektur target

```mermaid
flowchart TB
    subgraph UI["src/renderer — React 18 + TypeScript"]
        RT["React Router<br/>/overview /notes /scrum /files /inbox /archive /settings"]
        PG["pages/"]
        CP["components/ui<br/>shadcn + Radix"]
        TQ["TanStack Query<br/>cache + invalidate"]
        ZS["Zustand<br/>UI state saja"]
        IPC["lib/ipc<br/>invoke bertipe + zod"]
    end

    RT --> PG
    PG --> CP
    PG --> TQ
    PG --> ZS
    TQ --> IPC
    ZS -.->|hanya UI| PG

    IPC -->|"invoke()"| TC["Tauri core"]
    TC --> BE["src-tauri/src/commands/*<br/>error.rs, db/*"]
    BE --> DB[("workspace.db")]
    BE --> FS["Notes/ Projects/ Files/ Exports/"]
```

Pemisahan tanggung jawab yang menjadi inti perubahan:

```mermaid
flowchart LR
    S["SQLite"] -->|"invoke list_*"| Q["TanStack Query cache"]
    Q -->|"data"| V["Komponen"]
    V -->|"mutasi invoke"| S
    S -.->|"invalidateQueries"| Q
    U["Klik, buka dialog,<br/>sidebar, filter"] --> Z["Zustand"]
    Z -->|"state UI"| V
```

Aturan: **kalau data itu ada di SQLite, jangan simpan di Zustand.** Ini kesalahan yang paling sering terjadi saat migrasi dari pola `state` global seperti sekarang.

---

## 4. Struktur folder target

```
.
├── index.html                     # entry Vite (root, minimal)
├── vite.config.ts
├── tsconfig.json / tsconfig.node.json
├── biome.json
├── package.json                   # scripts pakai bun
├── src/
│   ├── renderer/
│   │   ├── main.tsx
│   │   ├── app/
│   │   │   ├── router.tsx
│   │   │   ├── providers.tsx      # QueryClient, Theme, Toaster
│   │   │   └── app-shell.tsx      # sidebar + topbar + outlet
│   │   ├── pages/
│   │   │   ├── overview/
│   │   │   ├── notes/
│   │   │   ├── projects/
│   │   │   ├── scrum/
│   │   │   ├── files/
│   │   │   ├── inbox/
│   │   │   ├── archive/
│   │   │   ├── assistant/
│   │   │   └── settings/
│   │   ├── components/
│   │   │   ├── ui/                # shadcn: button, dialog, select, ...
│   │   │   └── <domain>/          # note-list, task-row, sprint-header, ...
│   │   ├── stores/                # zustand: ui-store, draft-store
│   │   ├── lib/
│   │   │   ├── ipc/
│   │   │   │   ├── client.ts      # invoke + normalisasi error
│   │   │   │   ├── schemas.ts     # zod
│   │   │   │   ├── notes.ts
│   │   │   │   ├── tasks.ts
│   │   │   │   ├── projects.ts
│   │   │   │   ├── sprints.ts
│   │   │   │   ├── files.ts
│   │   │   │   ├── settings.ts
│   │   │   │   └── workspace.ts
│   │   │   ├── query/keys.ts
│   │   │   └── utils.ts
│   │   ├── styles/globals.css
│   │   └── types/
│   └── shared/                    # tipe yang dipakai lintas layer
├── src-tauri/
│   ├── tauri.conf.json            # konfigurasi bersama
│   ├── tauri.conf.dev.json        # devUrl + CSP dev
│   ├── tauri.conf.prod.json       # frontendDist ../dist
│   └── src/
│       ├── lib.rs                 # tipis: builder + state
│       ├── error.rs               # AppError -> Serialize
│       ├── db/
│       │   ├── mod.rs             # open_workspace_database
│       │   ├── migrations.rs
│       │   └── models.rs
│       └── commands/
│           ├── workspace.rs notes.rs tasks.rs
│           ├── projects.rs sprints.rs files.rs settings.rs
├── tests/
│   ├── unit/                      # vitest
│   └── e2e/                       # playwright + mock IPC
└── tools/run-tauri.mjs            # tetap dipakai (workaround linker Windows)
```

Konvensi `src/renderer` + `src/shared` mengikuti Termul supaya kalau kamu suatu saat membuka repo mereka, layout-nya familiar.

---

## 5. Fase kerja

### Fase 0 — Baseline & jaring pengaman

**Estimasi: 0,5 hari** · **Status: sebagian selesai**

- [x] `git init` + baseline commit (`8114245`), branch `feat/react-migration`.
- [x] `.gitignore` diperketat: `.vsenv.txt`, log build, `dist/`, `src-tauri/gen/`.
- [x] Catat perilaku yang harus dipertahankan dari `FLOW.md` §10 sebagai daftar invariant.
- [ ] Simpan snapshot database contoh + 3 workspace fixture (kosong, terisi, banyak data) di `tests/fixtures/`.
- [ ] Screenshot baseline semua layar ke `.audit/baseline/` untuk pembanding visual.
- [ ] Pastikan `bun run legacy:build` sukses dari kondisi bersih (dev sudah diverifikasi).

**Gate:** app legacy berjalan, fixture siap.

---

### Fase 1 — Scaffold React + Vite

**Estimasi: 0,5–1 hari** · **Status: selesai (commit `4742325`)**

- [x] `bun add react@18 react-dom@18 react-router-dom@6 @tanstack/react-query zustand zod`
- [x] `bun add -d vite @vitejs/plugin-react typescript @types/react@18 @types/react-dom@18 @types/node`
- [x] `bun add @tauri-apps/api` — dipin **exact 2.11.1** agar cocok dengan crate `tauri 2.11.5` (Tauri menolak major/minor berbeda).
- [x] Plugin Tauri (`dialog`, `opener`) **ditunda ke Fase 5.5**, karena paket JS tanpa crate Rust-nya belum berfungsi.
- [x] Buat `vite.config.ts`: `server.port = 1420`, `strictPort: true`, `clearScreen: false`, `envPrefix: ["VITE_", "TAURI_"]`, alias `@`.
- [x] `index.html` baru: hanya `<div id="root">` + `<script type="module" src="/src/renderer/main.tsx">`.
- [x] Halaman bukti `bootstrap-proof.tsx`: membaca `bootstrap_workspace` + 5 `list_*` lewat TanStack Query.
- [x] Renderer legacy dipindah ke `legacy/`; `prepare-web.mjs`, `check-ui.mjs`, dan `tailwind.config.cjs` disesuaikan.
- [x] Pecah konfigurasi Tauri: `tauri.conf.json` (base), `.dev.json`, `.prod.json`, `.legacy.json`.
- [x] `devCsp` mengizinkan `ws://localhost:1420` untuk HMR; CSP produksi tidak dilonggarkan.
- [x] Scripts baru di `package.json`:

```json
{
  "dev": "node tools/run-tauri.mjs dev --config src-tauri/tauri.conf.dev.json",
  "dev:web": "vite",
  "build": "node tools/run-tauri.mjs build --config src-tauri/tauri.conf.prod.json",
  "build:web": "vite build",
  "typecheck": "tsc --noEmit -p tsconfig.json && tsc --noEmit -p tsconfig.node.json",
  "check": "biome check .",
  "test": "vitest run",
  "test:e2e": "playwright test"
}
```

- [x] Simpan legacy sebagai `legacy/index.html` + `legacy/desktop-runtime.js`, tetap bisa dijalankan via `bun run legacy:dev`.
- [x] **Biome 2.6.7** dipasang sebagai linter + formatter (`biome.json`, preset recommended, `noExplicitAny: error`, `tailwindDirectives`). `bun run check` bersih; 85 file diformat sekali di awal, lalu perbaikan lint nyata (key React, a11y).

**Gate:** ✅ `bun run dev` membuka window Tauri berisi React, `invoke("bootstrap_workspace")` mengembalikan path database — diverifikasi visual (`.audit/fase1-proof.png`) dan `bun run typecheck` + `bun run build:web` bersih.

---

### Fase 2 — Design system & token

**Estimasi: 1–1,5 hari** · **Status: selesai**

- [x] Tailwind v4: `tailwindcss@4` + `@tailwindcss/vite`; `src/renderer/styles/globals.css` dengan `@import "tailwindcss"` + `@theme inline`.
- [x] Legacy dibekukan: CSS hasil build disimpan di `legacy/tailwind.css`, jadi Tailwind v3 dilepas tanpa memutus `legacy:dev`. `styles.css` dan `tailwind.config.cjs` dihapus.
- [x] shadcn/ui (`components.json`, style new-york, base neutral) + 16 komponen:
      `button, input, textarea, label, select, dialog, checkbox, badge, card, separator, scroll-area, tooltip, progress, tabs, dropdown-menu, sonner`.
- [x] Bundle font lokal: `@fontsource-variable/dm-sans` + `manrope`, diimpor dari `globals.css` (Google Fonts dilepas).
- [x] Token lama dipetakan ke variabel shadcn (`--background`, `--foreground`, `--muted-foreground`, `--border`, `--primary`) dengan palet neutral gelap.
- [x] `sonner` dipasang sebagai toast tunggal lewat `components/ui/sonner.tsx`.
- [x] `framer-motion` **sengaja ditunda** sampai ada animasi yang benar-benar butuh.
- [x] Halaman bukti `app/style-lab.tsx` mencakup semua komponen di atas + status IPC.

Catatan kompatibilitas: komponen shadcn terbaru ditulis untuk React 19 (`ref` sebagai prop). Karena project memakai React 18, `Button` dan `Badge` dibungkus `forwardRef`. Kalau nanti `shadcn add` dipakai lagi untuk komponen yang dipasang lewat `asChild`, pola yang sama perlu diterapkan.

**Gate:** ✅ halaman style lab menampilkan Button, Dialog, Select, Toast, Tabs, dan Progress dengan token yang sama; `bun run typecheck` + `bun run build:web` bersih; bukti visual `.audit/fase2-style-lab.png`.

---

### Fase 3 — Data layer bertipe

**Estimasi: 1 hari** (fondasi, dipakai ulang oleh semua modul) · **Status: selesai**

- [x] `lib/ipc/client.ts`: `AppError` (menyimpan nama command), `isDesktop()`, `call()`, dan `callParsed(command, parse, args)` yang memvalidasi payload sebelum masuk React.
- [x] `lib/ipc/schemas.ts`: zod untuk `Note`, `Task`, `Project`, `Sprint`, `FileAsset`, `FilePreview`, `ProviderSettings`, `SearchHit`, `WorkspaceStatus`.
      Semua `snake_case` → `camelCase` dipetakan lewat `transform` **di boundary**; Rust tidak diubah.
- [x] `lib/ipc/{workspace,notes,tasks,projects,sprints,files,settings,search}.ts`: satu fungsi per perintah IPC, tidak ada `invoke` yang tersebar di komponen.
- [x] `lib/query/keys.ts`: satu sumber query key (`notes`, `tasks`, `projects`, `sprints`, `files`, `filePreview(id)`, `provider`, `search(term)`, `workspace`).
- [x] Hooks per domain di `src/renderer/hooks/`: `use-workspace`, `use-notes`, `use-tasks`, `use-projects`, `use-sprints`, `use-files`, `use-settings`, `use-search`.
- [x] Semua mutasi: `onSuccess` → `invalidateQueries` pada key terkait + toast `sonner`; `onError` → toast pesan Rust apa adanya.
- [x] `QueryClient` default: `retry: false`, `staleTime: 0`.
- [x] `import_file_bytes` tetap mengirim `number[]` (batas 50 MB dijaga di `files.ts`, sama seperti renderer legacy).
- [x] Vitest + jsdom: `vitest.config.ts` (alias `@`, include `tests/unit/**/*.test.ts`), 18 test untuk `client` (mock `@tauri-apps/api/core`) dan seluruh schema. Script `test` / `test:watch` ditambahkan.

**Gate:** ✅ `useWorkspace`, `useNotes`, `useTasks`, dan `useProjects` membaca data nyata tanpa `any` — angka 0 di `.audit/fase3-data-layer.png` berasal dari workspace yang memang kosong (`–` akan muncul kalau query gagal). `bun run typecheck`, `bun run test` (18 lulus), dan `bun run build:web` bersih.

Catatan: zod menambah ±90 KB ke bundle (405 → 496 KB). Kalau nanti perlu dikecilkan, `zod/mini` bisa dipertimbangkan; ditunda sampai code-splitting Fase 5 selesai.

---

### Fase 4 — Shell & routing

**Estimasi: 1 hari** · **Status: selesai**

- [x] `app-shell.tsx`: sidebar (primary + secondary nav), topbar (breadcrumb, search, quick add, notifikasi, profil) — struktur visual sama seperti sekarang, tapi sebagai komponen.
- [x] Route: `/overview`, `/notes`, `/scrum`, `/files`, `/inbox`, `/archive`, `/settings`, plus `/assistant` dan `/discover`. Deep link note memakai query `?note=<id>` (setara `/notes/:id`, tanpa menambah endpoint backend).
- [x] Hapus trik `openModuleSection` (sembunyikan section) dan `openRuntimeView` (panel overlay). Setiap modul jadi halaman nyata.
- [x] `stores/ui-store.ts`: `sidebarCollapsed`, `commandOpen`, `quickAddOpen`/`quickAddTab`, `taskDraft`, `assistantSeed`, `apiKey`.
- [x] Command palette (`cmdk`) untuk `Ctrl+K`: pindah modul, quick add, cari workspace.
- [x] Quick add menjadi satu dialog dengan tiga tab: Note / Task / File.
- [x] Error boundary global + halaman fallback.

**Gate:** ✅ semua nav item membuka route yang benar, `Ctrl+K` berfungsi, dan setiap halaman tertangkap di `.audit/fase4-*.png`.

---

### Fase 5 — Migrasi modul

Urutan dipilih dari risiko terendah ke tertinggi. Satu modul = satu PR/commit besar.

| #   | Modul                  | Isi                                                                                            | Perintah IPC                                                                                                                           | Status |
| --- | ---------------------- | ---------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| 5.1 | **Overview**           | focus card, progress, task hari ini, note terbaru, ringkasan sprint, recent files              | `list_*` (dari cache)                                                                                                                  | ✅     |
| 5.2 | **Notes**              | list, editor, create/edit/delete/archive, tag, preview, convert to task                        | `list_notes, create_note, update_note, delete_note, archive_note, convert_note_to_task`                                                | ✅     |
| 5.3 | **Inbox & Archive**    | daftar `needs_triage`, triage (pilih project + sprint), archive, dismiss, restore              | `list_tasks, triage_task, archive_task, dismiss_task, restore_task`                                                                    | ✅     |
| 5.4 | **Scrum**              | board 4 kolom, tombol transisi status (bukan drag & drop), set sprint, filter sprint, progress | `set_task_status, set_task_sprint, list_sprints, create_sprint, create_project`                                                        | ✅     |
| 5.5 | **Files**              | import, list, preview dialog, buka native                                                      | `list_file_assets, import_file_bytes, preview_file_asset, open_file_asset`                                                             | ✅     |
| 5.6 | **Search**             | global search + hasil terkelompok, dipakai palette dan notch                                   | `search_workspace`                                                                                                                     | ✅     |
| 5.7 | **Settings & Storage** | provider form, kartu workspace, export snapshot/copy, restore, integrity check                 | `get_provider_settings, save_provider_settings, export_* , restore_workspace_backup, check_workspace_integrity, open_workspace_folder` | ✅     |
| 5.8 | **Assistant**          | chat thread, grounding lokal, sumber bisa diklik, draft task, provider opsional                | `search_workspace` + HTTP provider                                                                                                     | ✅     |

Catatan per modul:

- **5.3 Inbox** sekaligus memperbaiki temuan `FLOW.md` §11 #1: triage sekarang membuka pemilih project/sprint, bukan memakai `projects[0]`.
- **5.4 Scrum** sengaja **tidak** memakai `@dnd-kit`: backend memvalidasi transisi, jadi tombol "next status" lebih jujur daripada drag yang bisa ditolak. Ini juga menghindari dependency 40 KB untuk satu layar.
- **5.5 Files** masih memakai `import_file_bytes` (bukan `register_file_asset`) supaya perilakunya identik dengan legacy; `register_file_asset` tetap tersedia di backend untuk fase berikutnya.
- **5.8 Assistant** tidak memakai streaming — itu fitur baru, bukan migrasi.

**Gate:** ✅ kedelapan modul berfungsi terhadap database nyata; bukti visual di `.audit/fase5-*.png`.

### Fase 5.9 — Fitur baru (setelah parity)

**Status: selesai**

- [x] **Notch ala Dynamic Island.** Jendela Tauri kedua (`notch`) dibuat di `setup()`: 420×46, transparan, tanpa dekorasi, always-on-top, skip taskbar, diposisikan di tengah-atas monitor aktif. Membesar ke 420×312 saat hover (`setSize`), berisi now-playing, kontrol playback, dan pencarian workspace.
- [x] **Spotify / media.** Lewat Windows SMTC (`GlobalSystemMediaTransportControlsSessionManager`) — tanpa OAuth, tanpa API key. `media_now_playing` + `media_control`, polling 3 detik.
- [x] **Web search.** `web_search` memakai Brave Search HTML (`search.brave.com`). DuckDuckGo tidak dipakai karena `html.duckduckgo.com` dan `lite.duckduckgo.com` mengembalikan HTTP 000 di jaringan ini.
- [x] **GitHub search.** `github_search` ke `https://api.github.com/search/repositories` (10 req/menit tanpa token), ditampilkan di halaman Discover.
- [x] `open_external` untuk membuka hasil di browser default.
- [x] `src-tauri/capabilities/default.json` berisi izin minimum untuk jendela `main` + `notch`.

---

### Fase 6 — Rapikan backend Rust

**Estimasi: 1–1,5 hari** (bisa paralel dengan Fase 5)

- [ ] Pecah `lib.rs` 1.577 baris menjadi `commands/*` + `db/*` + `error.rs`, pindahkan test yang ada (`transition_allowed`, `sha256_file`, `safe_segment`) tanpa mengubah perilaku.
- [ ] `AppError` yang mengimplementasikan `Serialize` → pesan error konsisten untuk UI.
- [ ] Command baru yang dibutuhkan React (belum ada di backend): - `list_projects` sudah ada, tapi belum ada detail project → tambah `get_project(project_id)`, `update_project`, `archive_project`. - `restore_note(note_id)` untuk menutup gap Archive note (`FLOW.md` §11).
- [ ] Pastikan semua command tetap `snake_case` di serde; konversi ke camelCase dilakukan di zod.
- [ ] `cargo test` tetap hijau.

**Gate:** `cargo test` lulus, `cargo clippy` tanpa warning baru.

---

### Fase 7 — Test & CI

**Estimasi: 1–2 hari** (berjalan sepanjang Fase 5, bukan di akhir)

- [x] Vitest: unit untuk `ipc/client`, `schemas`, `format`, `assistant`, dan skema integrasi (media/web/GitHub). 31 test lulus.
- [ ] Testing Library: render `<NotesPage />` dengan `QueryClientProvider` + mock IPC.
- [ ] Playwright: jalankan terhadap `vite dev` dengan harness `tests/e2e/mock-ipc.ts` yang mengisi `window.__TAURI_INTERNALS__`. Skenario minimal: 1. buat note → muncul di list 2. convert note → muncul di Inbox 3. triage task ke project + sprint → hilang dari Inbox, muncul di Scrum 4. ubah status task → progress berubah 5. import file → muncul di Files 6. search menemukan note 7. export snapshot mengembalikan path 8. assistant tanpa provider menjawab dari sumber lokal
- [x] Verifikasi manual setara e2e di app nyata: semua 9 halaman, notch, Brave search, dan GitHub search tertangkap di `.audit/`.

**Gate:** 8 skenario e2e hijau, `bun run check` bersih.

---

### Fase 8 — Cutover & pembersihan

**Estimasi: 0,5 hari** · **Status: selesai (kecuali penghapusan legacy, menunggu konfirmasi)**

- [x] `frontendDist` = `../dist`; `bun run dev` dan `bun run build` memakai renderer React.
- [x] Installer produksi dibuild dan dijalankan: `Vestra_0.2.0_x64-setup.exe` + `Vestra_0.2.0_x64_en-US.msi`.
- [x] Aplikasi hasil build dibuka langsung dari `target/release/vestra.exe` dan menampilkan Overview + notch Spotify.
- [ ] Hapus dari repo (setelah konfirmasi): `legacy/`, `tools/prepare-web.mjs`, `tools/lucide-entry.mjs`, `tools/check-ui.mjs`. Sekarang masih ada, tetapi tidak dirujuk build produksi.
- [ ] Arsipkan 30+ file `.patch` di root ke `archive/patches/`.
- [x] `bun.lock` menjadi lockfile aktif; `package-lock.json` tidak dipakai script.
- [x] `README.md` mencerminkan stack, perintah, notch, SMTC, dan pencarian.
- [x] Versi `0.2.0` dan installer teruji.

**Gate:** ✅ installer 0.2.0 terbangun, executable hasil build membuka workspace lama (skema v3) tanpa migrasi tambahan.

---

## 6. Estimasi total

| Fase               | Estimasi                      |
| ------------------ | ----------------------------- |
| 0. Baseline        | 0,5 hari                      |
| 1. Scaffold        | 0,5–1 hari                    |
| 2. Design system   | 1–1,5 hari                    |
| 3. Data layer      | 1 hari                        |
| 4. Shell & routing | 1 hari                        |
| 5. Modul (8 buah)  | 7,5–9,5 hari                  |
| 6. Backend tidy    | 1–1,5 hari                    |
| 7. Test & CI       | 1–2 hari                      |
| 8. Cutover         | 0,5 hari                      |
| **Total**          | **±14–18 hari kerja efektif** |

Ini estimasi untuk satu orang yang mengerjakan berurutan. Fase 6 dan 7 bisa tumpang tindih dengan Fase 5, jadi kalender bisa lebih pendek kalau dikerjakan paralel.

---

## 7. Risiko & mitigasi

| Risiko                                                             | Dampak                              | Mitigasi                                                                                                           |
| ------------------------------------------------------------------ | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Migrasi melebar jadi redesign                                      | Waktu 2× lipat                      | Parity-first. Perubahan visual hanya token & komponen, bukan layout baru. Screenshot baseline sebagai patokan.     |
| Data user rusak                                                    | Fatal                               | Skema tidak diubah di Fase 5. Semua percobaan pakai fixture + workspace salinan. Restore workspace tetap tersedia. |
| Dua codebase jalan bersamaan                                       | Bug diperbaiki di tempat yang salah | Aturan satu arah: setelah modul pindah, legacy dibekukan. Legacy hanya untuk fallback, tidak menerima fitur.       |
| Tailwind v3 → v4 mengubah nilai kelas                              | Tampilan bergeser                   | Pindahkan token dulu di Fase 2, verifikasi visual, baru pindahkan komponen.                                        |
| CSP memblokir sesuatu di dev (HMR ws)                              | Dev server tidak connect            | `devCsp` terpisah di `tauri.conf.dev.json`; CSP produksi tidak dilonggarkan.                                       |
| shadcn/ui menambah banyak dependency Radix                         | Bundle membesar                     | Tambah komponen sesuai kebutuhan saja, cek ukuran bundle di tiap fase.                                             |
| Bun belum teruji di mesin lain                                     | Build gagal di CI/komputer lain     | `npm` tetap jalan sampai Fase 8; `bun.lock` baru jadi satu-satunya lockfile setelah stabil.                        |
| `tools/run-tauri.mjs` bergantung pada path Visual Studio hardcoded | Build gagal kalau VS pindah versi   | Sudah ada fallback `VSDEVCMD` env. Catat sebagai utang teknis, bukan bagian migrasi.                               |

---

## 8. Definition of Done

Migrasi dianggap selesai kalau semua ini benar:

1. `bun run dev` menjalankan app Tauri dengan HMR.
2. `bun run build` menghasilkan installer NSIS + MSI yang bisa dipasang.
3. Semua 8 modul di `FLOW.md` §3 berfungsi dengan perintah IPC yang sama.
4. Invariant `FLOW.md` §10 tetap berlaku: SQLite satu-satunya sumber kebenaran, API key tidak dipersistensi, transisi status divalidasi backend.
5. Workspace lama (database + folder) terbuka tanpa langkah migrasi manual.
6. `bun run check`, `bun run typecheck`, `bun run test`, `bun run test:e2e` hijau.
7. Tidak ada file legacy yang masih dirujuk build produksi.
8. `README.md` mencerminkan perintah dan struktur baru.

---

## 9. Perubahan perintah harian

| Tugas               | Sebelum                 | Sesudah                                   |
| ------------------- | ----------------------- | ----------------------------------------- |
| Dev desktop         | `npm run desktop:dev`   | `bun run dev`                             |
| Build installer     | `npm run desktop:build` | `bun run build`                           |
| Build renderer saja | `npm run prepare:web`   | `bun run build:web`                       |
| Cek UI              | `npm run check:ui`      | `bun run test` + `bun run typecheck`      |
| Lint/format         | —                       | `bun run check` / `bun run check --write` |
| Test e2e            | —                       | `bun run test:e2e`                        |

`tools/run-tauri.mjs` tetap dipakai di balik `bun run dev` / `bun run build` karena menangani `VsDevCmd` dan path `link.exe` di Windows.

---

## 10. Keputusan (disetujui 12 November 2026)

| Keputusan       | Hasil                                                                                                        | Tanggal     |
| --------------- | ------------------------------------------------------------------------------------------------------------ | ----------- |
| Cakupan         | **Parity dulu** — 8 modul yang ada dipindah apa adanya. `Projects` view dikerjakan terpisah setelah cutover. | 12 Nov 2026 |
| Version control | **`git init` dulu**, commit baseline, kerja di branch `feat/react-migration`.                                | 12 Nov 2026 |
| Package manager | **Bun** — `package-lock.json` diganti `bun.lock` di Fase 8 setelah stabil.                                   | 12 Nov 2026 |

Masih terbuka:

1. **Nasib file `.patch`.** Rencana ini mengarsipkannya ke `archive/patches/`, bukan menghapus. Konfirmasi kalau kamu ingin perlakuan lain.
