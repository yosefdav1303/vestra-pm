// A workspace from an earlier Dev build opens in the current one with every row and file as it was.
// Usage: node scripts/test-upgrade-keeps-data.mjs <earlier Dev exe> [current Dev exe]
import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import assert from "node:assert/strict";

const args = process.argv.slice(2);
if (!args[0]) throw new Error("Supply the path to an earlier Dev build.");
const old = resolve(args[0]);
const current = resolve(args[1] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/keeps-data-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);

function run(name, page, steps = [], exe = current) {
  const file = join(temp, name);
  writeFileSync(file + ".json", JSON.stringify(steps.map((step, i) => ({ t: (i + 1) * 0.25, ...(typeof step === "string" ? { key: step } : step) }))));
  execFileSync(exe, ["--script", file + ".json", "--snap", file + ".png", "--scale", "1", "--size", "1280x800", page], { env, windowsHide: true, timeout: 60000, stdio: "pipe" });
}

run("old", "home", ["welcome-name", { paste: "QA" }, "welcome-go"], old);
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"));
const rows = (sql) => db.prepare(sql).all().map((row) => ({ ...row }));
const T = 1_790_000_000;
const add = (table, list) => {
  for (const row of list) {
    const keys = Object.keys(row);
    db.prepare(`INSERT INTO ${table}(${keys.join(",")}) VALUES(${keys.map(() => "?").join(",")})`).run(...keys.map((k) => row[k]));
  }
};
const many = (n, make) => Array.from({ length: n }, (_, i) => make(i + 1));

add("projects", many(3, (i) => ({ id: 100 + i, name: `Project ${i}`, description: `About ${i}`, status: ["active", "paused", "done"][i - 1], created_at: T + i, updated_at: T + i, color: ["", "#0ea5e9", "#22c55e"][i - 1] })));
add("sprints", many(2, (i) => ({ id: 100 + i, project_id: 100 + i, name: `Sprint ${i}`, goal: `Goal ${i}`, status: ["active", "planned"][i - 1], starts_at: T, ends_at: T + 604800, created_at: T, updated_at: T + i })));
add("notes", many(12, (i) => ({ id: 200 + i, title: `Note ${i}`, folder: i % 2 ? "Inbox" : "Meetings/2026", tags: i % 3 ? "a, b" : "", body: `# Note ${i}\n\nText with "quotes", emoji \u{1F98A} and Bahasa.\n\n- [ ] one\n- [x] two\n`, updated_at: T + i, parent_id: i === 4 ? 201 : null, favorite: i === 2 ? 1 : 0, deleted_at: i > 9 ? T + 500 : null, project_id: i % 4 ? null : 101 })));
add("tasks", many(20, (i) => ({
  id: 300 + i, title: `Task ${i}`, description: `Details ${i}\nSecond line`, status: ["todo", "in_progress", "done", "todo"][i % 4], priority: ["low", "medium", "high", "urgent"][i % 4], project_id: i % 3 ? 101 : null, sprint_id: i % 5 ? null : 101, source_note_id: i === 7 ? 203 : null, needs_triage: i % 2,
  created_at: T + i, updated_at: T + i, completed_at: i % 4 === 2 ? T + 900 : null, dismissed_at: null, due_date: i % 2 ? T + 86400 * 400 : null, owner: i === 1 ? "Someone" : "", estimate: i === 1 ? "3h" : "", requirement: "", start_date: i === 1 ? T + 86400 : null, parent_id: i === 2 ? 301 : null, recurrence: "", depends_on: i === 5 ? "301" : "", custom_fields: i === 6 ? '{"Area":"North"}' : "{}", recurring_parent_id: null, recurrence_anchor: null, deleted_at: i === 20 ? T + 600 : null, duration_minutes: i === 8 ? 45 : null,
})));
add("task_comments", many(52, (i) => ({ id: 400 + i, task_id: 301 + (i % 19), body: `Comment ${i}`, kind: "comment", created_at: T + i })));
add("note_versions", many(7, (i) => ({ id: 500 + i, note_id: 201, title: `Note 1 v${i}`, folder: "Inbox", tags: "", body: `Earlier text ${i}`, created_at: T + i })));
add("canvases", many(6, (i) => ({ id: 600 + i, name: `Canvas ${i}`, created_at: T + i })));
add("canvas_items", many(129, (i) => ({ id: 700 + i, kind: i % 10 ? "sticky" : "connector", x: i * 1.5, y: -i, w: 170, h: i % 7 ? 0 : 90, text: `Item ${i}`, color: "amber", from_id: i % 10 ? null : 701, to_id: i % 10 ? null : 702, updated_at: T + i, canvas_id: i % 7 ? 600 + (i % 7) : 1 })));
add("focus_sessions", many(17, (i) => ({ id: 900 + i, task_id: i % 2 ? 301 : null, started_at: T + i * 3600, seconds: 1500 })));
add("work_blocks", many(2, (i) => ({ id: 950 + i, task_id: 301, starts_at: T + 86400 * 300 * i, ends_at: T + 86400 * 300 * i + 3600, remind: 0 })));
const file = (path, body) => { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), body); return Buffer.byteLength(body); };
add("file_assets", many(5, (i) => { const path = `Files/Folder ${i % 2}/File ${i}.txt`; return { id: 1000 + i, name: `File ${i}.txt`, relative_path: path, mime_type: "text/plain", size_bytes: file(path, `Contents of file ${i}\n`), folder: `Files/Folder ${i % 2}`, preview_status: "ready", index_status: "indexed", availability: "available", created_at: T, updated_at: T + i, project_id: i === 1 ? 101 : null, sprint_id: null, external_path: "" }; }));
add("task_files", [{ task_id: 301, file_id: 1001 }]);
add("bots", [{ id: 1, name: "Rani", instructions: "Only overdue tasks" }, { id: 2, name: "Oni", instructions: "" }].map((b) => ({ ...b, daily: 0, hour: 9, watch: 0 })));
add("bot_runs", [{ bot: 1, title: "Old report", body: "Survey", at: 1 }]);
const setting = (key, value) => db.prepare("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(key, value, T);
setting("native.chats", JSON.stringify({ folders: ["Weekly"], chats: [{ id: 1, title: "Plan", folder: "Weekly", turns: [[true, "Hello"], [false, "Hi"]] }] }));
setting("native.chats.bot.1", JSON.stringify({ folders: [], chats: [{ id: 1, title: "Rani", folder: "", turns: [[true, "A"], [false, "B"]] }] }));
setting("native.theme", "light");
setting("backup.auto_enabled", "false");

const tables = rows("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map((r) => r.name);
const columns = Object.fromEntries(tables.map((t) => [t, rows(`PRAGMA table_info(${t})`).map((c) => c.name)]));
const read = () => Object.fromEntries(tables.map((t) => [t, rows(`SELECT ${columns[t].join(",")} FROM ${t} ORDER BY rowid`)]));
const files = () => {
  const found = {};
  (function walk(dir) {
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (entry === ".vestra") continue;
      if (statSync(path).isDirectory()) walk(path);
      else found[relative(root, path)] = createHash("sha256").update(readFileSync(path)).digest("hex");
    }
  })(root);
  return found;
};
const before = read(), disk = files();
const total = Object.values(before).reduce((n, list) => n + list.length, 0);

// Every main page once, then a second start, so a change made on any of them would show.
run("home", "home"); run("tasks", "tasks"); run("notes", "notes"); run("canvas", "canvas"); run("files", "files");
run("bots", "assistant", ["bot-1", "bot-work"]);
run("again", "home");

const after = read();
const changed = [];
for (const t of tables) {
  const had = before[t], has = after[t];
  const lost = had.filter((row) => !has.some((r) => JSON.stringify(r) === JSON.stringify(row)));
  const fresh = has.length - had.length;
  if (lost.length || fresh) changed.push({ table: t, lost, more: fresh });
}
for (const c of changed) console.log(`${c.table}: ${c.lost.length} changed or missing, ${c.more >= 0 ? "+" : ""}${c.more} rows`, c.lost.slice(0, 3).map((r) => JSON.stringify(r).slice(0, 160)));
// The app may save its own settings; what the user made must match exactly.
// Old tasks nobody touched bring one reminder from Vestra, and only one however often the app starts.
const added = after.bot_runs.filter((run) => !before.bot_runs.some((had) => had.id === run.id));
const reports = db.prepare("SELECT bot, extra FROM bot_runs WHERE id NOT IN (SELECT value FROM json_each(?))").all(JSON.stringify(before.bot_runs.map((run) => run.id)));
const clock = new Date();
const remind = clock.getHours() >= 8 && clock.getDay() % 6 !== 0;
assert.equal(added.length, remind ? 1 : 0, "one reminder about the old tasks, on weekdays from 08:00");
if (remind) {
  assert.equal(reports[0].bot, 0);
  assert.ok(JSON.parse(reports[0].extra).Reminder, "the new report is the reminder");
}
const reminded = (c) => c.table === "bot_runs" && !c.lost.length && c.more === 1;
const own = changed.filter((c) => !["settings", "schema_migrations", "workspace_meta"].includes(c.table) && !reminded(c));
assert.deepEqual(own, [], "the update changed rows the user made");
const kept = new Map(after.settings.map((r) => [r.key, r.value]));
for (const key of ["native.chats", "native.chats.bot.1", "native.theme", "backup.auto_enabled", "native.name"]) assert.equal(kept.get(key), before.settings.find((r) => r.key === key).value, key);
assert.deepEqual(files(), disk, "a file on disk changed");
assert.equal(db.prepare("PRAGMA integrity_check").get().integrity_check, "ok");
assert.deepEqual(rows("PRAGMA foreign_key_check"), []);
db.close();
console.log(`kept: ${total} rows in ${tables.length} tables and ${Object.keys(disk).length} files, after 7 starts of the new build`);
