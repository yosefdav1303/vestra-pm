import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bots-calendar-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);

function screen(name, actions, page = "assistant") {
  console.log(name);
  const json = join(temp, name + ".json");
  const image = join(temp, name + ".png");
  writeFileSync(json, JSON.stringify(actions.map((action, index) => ({
    t: (index + 1) * 0.25,
    ...(typeof action === "string" ? { key: action } : action),
  }))));
  execFileSync(exe, ["--script", json, "--snap", image, "--scale", "1", page],
    { env, windowsHide: true, timeout: 60000, stdio: "pipe" });
  assert(existsSync(image), name);
}

screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], "home");
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"));
const history = () => JSON.parse(db.prepare("SELECT value FROM settings WHERE key='native.chats'").get().value).chats[0];
const plan = () => history().slots.at(-1);
const blocks = () => db.prepare("SELECT * FROM work_blocks ORDER BY id").all();
const tasks = () => db.prepare("SELECT * FROM tasks ORDER BY id").all();
const send = paste => ["chat-input", { paste }, "ask"];
const tomorrow = new Date();
tomorrow.setDate(tomorrow.getDate() + 1);
tomorrow.setHours(9, 0, 0, 0);
const start = tomorrow.getTime() / 1000;
const add = db.prepare("INSERT INTO tasks(title,start_date,due_date,duration_minutes,created_at,updated_at) VALUES(?,?,?,?,0,0)");
for (const [title, minutes] of [["Invoice", 30], ["Design", null], ["Call", 60], ["Review", 15]]) {
  add.run(title, start, start + 48 * 3600, minutes);
}
const original = tasks();
screen("priorities", send("What should I work on today?"));
assert.match(history().turns.at(-1)[1], /Invoice/);
const open = ["chat-history", "chat-open-" + history().id];
screen("question", [...open, ...send("Susun waktu buat tiga prioritas itu sebelum lusa.")]);
assert.equal(plan().items.length, 3);
assert.equal(plan().items[1].minutes, null);
screen("duration", [...open, "bot-duration-3-45"]);
assert.equal(plan().items[1].minutes, 45);
assert.equal(blocks().length, 0);
screen("cancel", [...open, "bot-calendar-cancel-3"]);
assert.equal(plan().state, "Cancelled");
assert.equal(blocks().length, 0);

screen("retry", [...open, ...send("Find time for those three priorities before day after tomorrow.")]);
screen("reply", [...open, ...send("45 minutes each")]);
assert.equal(plan().turn, 7);
assert.deepEqual(plan().items.map(i => i.minutes), [30, 45, 60]);
screen("partial", [...open, "bot-slot-7-1"]);
assert.deepEqual(plan().items.map(i => i.selected), [true, false, true]);
const conflict = plan().items[2].slot;
db.prepare("INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(4,?,?,0)").run(conflict.start, conflict.end);
const previous = blocks();
screen("stale", [...open, "bot-schedule-7"]);
assert.deepEqual(blocks(), previous);
assert.equal(plan().state, "Review");
screen("refresh", [...open, "bot-calendar-refresh-7"]);
const chosen = plan().items.filter(i => i.selected);
assert.ok(chosen.every(i => i.slot.start >= start && i.slot.end <= plan().before));
assert.ok(chosen.every(i => i.slot.end <= conflict.start || i.slot.start >= conflict.end));
screen("approved", [...open, "bot-schedule-7"]);
assert.equal(plan().state, "Created");
const added = blocks().slice(previous.length);
assert.equal(added.length, 2);
for (const [index, block] of added.entries()) {
  const { task, slot } = chosen[index];
  assert.equal(block.task_id, task.id);
  assert.equal(block.starts_at, slot.start);
  assert.equal(block.ends_at, slot.end);
  assert.equal(block.id, plan().items.find(i => i.task.id === task.id).slot.id);
}
assert.deepEqual(tasks(), original);
screen("calendar", [...open, "bot-session-" + added[0].id]);
screen("undo", [...open, "bot-unschedule-7"]);
assert.equal(plan().state, "Undone");
assert.deepEqual(blocks(), previous);
assert.deepEqual(tasks(), original);
assert.equal(db.prepare("SELECT count(*) AS n FROM bot_jobs").get().n, 0);
db.close();
console.log("Calendar dev smoke test passed");
