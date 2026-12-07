# Vestra native (Rune)

Native Rust desktop frontend for Vestra drawn by [Rune](https://github.com/anomalyco/rune) (wgpu, no webview), sharing `<workspace>/.vestra/workspace.db` and workspace files through `vestra-core`.

```sh
cd native
cargo run --release                   # opens the main window and Notch
cargo run -- --snap today.png         # headless still of Today (debug builds only)
cargo run -- --snap tasks.png tasks   # headless still of Tasks
cargo run --release -- notch          # the Notch: a small always-on-top window
```

`VESTRA_WORKSPACE_ROOT` overrides the workspace folder; otherwise the location chosen in Settings (`workspace-location.txt`) or the default workspace directory is used. `VESTRA_LANG=id` switches to Indonesian.

Rune has no stable release yet, so `Cargo.toml` pins a `dev` revision and `[patch.crates-io]` entries must stay on that same revision.

The Assistant supports ACP agents, direct API keys (ChatGPT, Claude, Gemini, or custom OpenAI/Anthropic/Google/Ollama providers stored in the OS keyring under service `Vestra AI`), document attachments, DOCX export, skills, and local workspace search across notes, tasks, projects, and files.
