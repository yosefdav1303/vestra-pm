# UI/UX Plan — Ekspansi Multi-Peran Vestra PM (PM, BA & Pengguna Lain)

> **Base Codebase:** Vestra v0.6.0 (`ea53fe6`, branch `feat/react-migration`)
> **Prinsip:** Memanfaatkan skema SQLite dan halaman yang sudah ada (`tasks.requirement`, `tasks.custom_fields`, `tasks.depends_on`, `focus_sessions`, `canvas_items`, `notes`, `file_assets`, `Notch`) tanpa mengubah Vestra menjadi Jira/enterprise suite yang berat (`PRD.md` Non-goals).
> **Aturan UI & Copy:** Mematuhi `antislop` (kontras, fokus keyboard, zero decorative bloat, tanpa em-dash `—` di UI), serta `ui-casing.json` (Sentence case + `t()` + `i18n-id.ts`).

## 1. Ringkasan Celah & Solusi per Peran

| Peran | Kebutuhan Utama | Kondisi di v0.6.0 | Rencana Solusi UI/UX |
| :--- | :--- | :--- | :--- |
| **Product Manager** | Memprioritaskan backlog secara objektif, menjaga kapasitas sprint, mencatat keputusan produk | Prioritas masih manual (`urgent..low`), belum ada scoring matrix, decision log, atau capacity meter | **Backlog RICE Matrix**, **Sprint Capacity Warning**, & **Decision Log + Release Brief** (`09`) |
| **Business Analyst** | Melacak requirement ke task & status UAT, Acceptance Criteria (Gherkin), diagram alur bisnis | `tasks.requirement` baru berupa 1 text field tanpa matriks RTM, UAT checklist, atau template BA | **Requirements Traceability Matrix (RTM)**, **Gherkin AC**, **Template BRD/UAT**, & **Canvas BPMN Sync** (`10`) |
| **Developer / Freelancer / Researcher** | Rekap jam kerja per klien/project, catatan saling terhubung (`[[backlinks]]`), standup cepat | `focus_sessions` tercatat di DB tapi tanpa timesheet export; backlink baru rencana di `PRD.md` | **Workspace Role Presets**, **Wiki `[[Backlinks]]`**, **Focus Timesheet CSV**, & **1-Click Standup** (`11`) |
| **Semua Peran (High-Leverage)** | Mencari isi PDF/DOCX/XLSX (bukan nama file saja), navigasi keyboard cepat, export untuk pihak luar | Pencarian file baru metadata (`FLOW.md §6`), belum ada `Ctrl+K` terpadu & brief untuk klien | **FTS5 Full-Text Document Indexing**, **Global Command Palette (`Ctrl+K`)**, & **Stakeholder Brief Export** (`12`) |

## 2. Ekran Mockup & Desain Teknis (`design/vestra-pm-next/`)

Semua mockup memakai token `vestra-pm-next/base-next.css` (DM Sans Variable + Manrope Variable, obsidian surface `oklch(0.145..0.225)`, aksen tunggal `#6bb5ff`) dan dirender `1440x940`.

### Screen 09 — Product Manager: Backlog RICE, Sprint Capacity & Decision Log
![PM RICE Decision](png/09-pm-rice-decision.png)
- **File:** `design/vestra-pm-next/09-pm-rice-decision.html`
- **Integrasi:** Sub-tab `Backlog & RICE` di `scrum.tsx` + tab `Decisions` di `project-workspace.tsx`.
- **Data:** `tasks.custom_fields` JSON (`{ rice: { reach, impact, confidence, effort } }`) & decision notes/log.

### Screen 10 — Business Analyst: Requirements Traceability Matrix (RTM) & UAT
![BA Traceability UAT](png/10-ba-traceability-uat.png)
- **File:** `design/vestra-pm-next/10-ba-traceability-uat.html`
- **Integrasi:** Tab `Traceability` di `project-workspace.tsx`, skenario Gherkin di `task-sheet.tsx`, dan 4 template BA di `templates.ts` / `work-templates.ts` (BRD/FRD, User Story + Gherkin AC, Gap Analysis, UAT Checklist).
- **Data:** `tasks.requirement`, `tasks.source_note_id`, `tasks.custom_fields.ac`, serta jembatan **BPMN/Flow to Canvas** (`canvas_items`).

### Screen 11 — Pengguna Lain: Role Presets, `[[Backlinks]]` & Focus Timesheet
![Multi-Role Focus Backlinks](png/11-multi-role-focus-backlinks.png)
- **File:** `design/vestra-pm-next/11-multi-role-focus-backlinks.html`
- **Integrasi:** Preset switcher (`PM / BA · Developer · Freelancer · Research`), parsing `[[note]]` / `@REQ` + panel *Referenced by* di `notes.tsx`, serta agregasi `focus_sessions` + Export CSV (dengan tag billable) di `focus.tsx` & 1-click Standup di `today.tsx`.

### Screen 12 — Lintas Peran: FTS5 Document Indexing, Global `Ctrl+K` & Stakeholder Brief Export
![Document Indexing Command Palette Export](png/12-doc-index-palette-export.png)
- **File:** `design/vestra-pm-next/12-doc-index-palette-export.html`
- **Integrasi:** Ekstraksi teks PDF/DOCX/XLSX/MD ke virtual table SQLite **FTS5** saat import file di Rust, modal global `Ctrl+K` di `app-shell.tsx` + trigger Notch, dan export HTML/DOCX/Markdown Stakeholder Brief.

## 3. Tahapan Implementasi & Verifikasi

1. **Fase A (Lintas Peran):** FTS5 indexing dokumen + Global `Ctrl+K` + Wiki `[[Backlinks]]`.
2. **Fase B (PM & BA):** RICE Backlog + Sprint Capacity + Decision Log + RTM Matrix + Gherkin AC + BA Templates + Canvas BPMN sync.
3. **Fase C (Pengguna Lain & Eksternal):** Focus Timesheet CSV + 1-Click Standup + Stakeholder Brief Export.
4. **Gate Verifikasi:** `bun run typecheck`, `bun run test`, `bun run check`, `cargo test`, `node scripts/scan-casing.mjs src`, `node tools/check-ui.mjs`, plus padanan `t()` di `src/renderer/lib/i18n-id.ts`.
