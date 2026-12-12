# Vestra Productivity

Vestra is a local-first desktop productivity workspace for notes, project tracking, files, an assistant, and web search — now with a Dynamic Island-style notch at the top center of the screen.

## Tech stack

| Layer           | Technology                                        |
| --------------- | ------------------------------------------------- |
| Runtime         | Tauri 2                                           |
| Backend         | Rust + `rusqlite` (bundled SQLite)                |
| UI              | React 18 + strict TypeScript                      |
| Build           | Vite 8 + Bun                                      |
| Styling         | Tailwind CSS v4 + shadcn/ui (Radix)               |
| State           | TanStack Query (server data) + Zustand (UI state) |
| Routing         | React Router 6                                    |
| IPC validation  | zod at the boundary, `snake_case` → `camelCase`   |
| Tests           | Vitest + jsdom                                    |

The old renderer (`legacy/`) is still kept as a reference and can still be run, but it is **not** the default. Production builds do not touch it.

## Prerequisites (Windows)

- Bun 1.3+
- Stable Rust through `rustup`
- Visual Studio Build Tools with the _Desktop development with C++_ workload and the Windows SDK
- WebView2 Runtime

## Commands

```powershell
bun install
bun run dev          # desktop app + HMR
bun run build        # NSIS + MSI installers
bun run build:web    # renderer only
bun run typecheck
bun run test
```

Legacy fallback (not used by production builds):

```powershell
bun run legacy:dev
bun run legacy:build
```

## Notch (Dynamic Island)

A second window named `notch` is created in Rust during `setup()`:

- 420×46 px, transparent, undecorated, always-on-top, hidden from the taskbar
- positioned at the top center of the active monitor
- expands to 420×312 px when the pointer enters and shrinks when it leaves
- the `Notch` button in the top bar hides/shows it

Panel contents: now-playing information + playback controls, and workspace search. Clicking a search result raises the main window on the related page (through the `vestra:navigate` event).

## Spotify

The integration uses **Windows SMTC** (`GlobalSystemMediaTransportControlsSessionManager`), not the Spotify Web API:

- no login, OAuth, or API key required
- reads the title, artist, album, position, and duration
- controls `play` / `pause` / `toggle` / `next` / `previous`
- polls every 3 seconds because SMTC does not provide a simple push event

Any player that supports SMTC (Spotify, browsers, Groove) can be read; the app does not claim to be Spotify-specific.

## Web & GitHub search

The **Discover** page has two tabs:

- **Web** — Brave Search (`search.brave.com`). This is an intentional choice: `html.duckduckgo.com` and `lite.duckduckgo.com` returned HTTP 000 in the development network, Mojeek showed a captcha, and Ecosia returned 403.
- **GitHub** — `https://api.github.com/search/repositories`, sorted by stars. Without a token, the limit is 10 requests/minute.

Results open in the default browser through the `open_external` command. Workspace search remains separate and local.

## Local data

The Rust backend creates bundled SQLite in the Windows app data directory at `workspace/.vestra/workspace.db` and prepares the `Notes`, `Projects`, `Files`, and `Exports` folders. SQLite does not need to be installed separately.

On the Settings page: the `Workspace` card shows the root, database path, schema version, and provider status. `Export backup SQLite` creates a consistent snapshot through the SQLite Backup API and checks `integrity_check`. `Export workspace copy` creates a self-contained workspace folder containing the snapshot, `manifest.json`, and managed files with SHA-256 hashes. `Restore snapshot` validates a snapshot and restores it to a `Restored-<timestamp>` folder without overwriting the active workspace.

## Folder structure

```
index.html            # Vite entry (main window)
notch.html            # Vite entry (notch window)
src/renderer/         # React: app, pages, components, hooks, lib/ipc, stores, styles
src-tauri/src/        # lib.rs (commands + DB) + integrations.rs (SMTC, search)
src-tauri/capabilities/default.json
legacy/               # old renderer, fallback only
tests/unit/           # Vitest
tools/                # run-tauri, prepare-web, cargo (VsDevCmd wrapper)
```

## Scope

Available now: SQLite bootstrap/migrations, notes CRUD, task status + sprint assignment, Scrum board, Inbox triage with project/sprint pickers, Archive + restore, file import/preview/open, snapshot export & workspace copy, isolated restore, assistant with `search_workspace` grounding, optional AI providers (keys only in memory), notch + media control, web search, and GitHub search.

Not available yet: provider streaming, an OS credential vault for API keys, file-content indexing, a full native reader, and a confirmation-first agent runtime.

## Build output

- `src-tauri/target/release/vestra.exe`
- `src-tauri/target/release/bundle/nsis/Vestra_0.3.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/Vestra_0.3.0_x64_en-US.msi`
