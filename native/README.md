# Vestra native (Rune)

Phase 0 of moving the Vestra frontend off the webview: a native window drawn by
[Rune](https://github.com/anomalyco/rune) (wgpu, no webview) with Today and Tasks.

It opens the same `<workspace>/.vestra/workspace.db` as the Tauri app, read-only.
The Tauri app stays the only writer until this frontend reaches parity.

```sh
cd native
cargo run --release                          # opens the window
cargo run -- --snap today.png                # headless still of Today
cargo run -- --snap tasks.png tasks          # headless still of Tasks
```

`VESTRA_WORKSPACE_ROOT` picks the workspace folder, as in the Tauri backend. The
workspace location chosen in Settings is not read yet; the default location is used.
`VESTRA_LANG=id` switches to Indonesian.

Rune has no release, so `Cargo.toml` pins one `dev` revision, and the
`[patch.crates-io]` entries must stay on that same revision.
