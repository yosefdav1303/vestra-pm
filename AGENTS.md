<!-- antislop:start -->
## antislop

For UI, copy, people, mobile layout, or code comments work, load the antislop skill for the task:

- Core filter, always on: `antislop`
- UI / visual: `antislop-ui`
- Copy & text: `antislop-copywriting`
- People: `antislop-human`
- Mobile / responsive: `antislop-layoutmobile`
- Code comments: `antislop-code`
  Before starting, ask the user when antislop applies: during the work, or after it is done.
<!-- antislop:end -->

## UI text casing

Rules live in `ui-casing.json`. Short version: Sentence case for all UI text
(buttons, titles, headings, tabs, menus, labels, placeholders); badges and
eyebrows are written in Sentence case and uppercased with CSS. Product and menu
names in `names` (Home, Inbox, Tasks, Notch, …) keep their own case and stay
English in every language. Before adding or editing a user-facing string, match
its role's rule; check with `node scripts/scan-casing.mjs src`. UI strings go
through `t("English source")` with the Indonesian entry in
`src/renderer/lib/i18n-id.ts`.

## Build & verify (Windows)

- Rust/Tauri: `cd src-tauri && cargo check`
- Typecheck: `npx.cmd tsc --noEmit -p tsconfig.json` (`npx` without `.cmd` hits a WSL relay error in this shell)
- Unit tests: `npx.cmd vitest run`
- Lint/format: `node_modules/.bin/biome.exe check <files>` (bare `npx biome` pulls the wrong package; `notch.css` has pre-existing CRLF/format findings — don't reformat whole file)
- UI casing: `node scripts/scan-casing.mjs src`
