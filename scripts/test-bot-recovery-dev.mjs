// Blank bot list panel and failed provider requests. Build with `--features dev-install` first.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-recovery-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
console.log(temp);

/** Runs the actions, saves a picture, and returns what the window shows by key, plus its text. */
async function screen(name, actions, { page = "assistant", size = "1280x800", lang = "en" } = {}) {
  console.log(name);
  const file = (ending) => join(temp, name + ending);
  let t = 0;
  const events = actions.map((action) => {
    const { wait = 0.25, ...event } = typeof action === "string" ? { key: action } : action;
    t += wait;
    return { t, ...event };
  });
  writeFileSync(file(".json"), JSON.stringify(events));
  const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: lang };
  await promisify(execFile)(exe, ["--script", file(".json"), "--snap", file(".png"), "--tree",
    file(".tree.json"), "--scale", "1", "--size", size, page], { env, windowsHide: true, timeout: 90000 });
  const keys = new Map();
  const words = [];
  (function walk(node) {
    if (node.key) keys.set(node.key, node.bounds);
    for (const text of [node.name, node.value]) if (typeof text === "string") words.push(text);
    for (const child of node.children ?? []) walk(child);
  })(JSON.parse(readFileSync(file(".tree.json"), "utf8")).accessibility);
  return { keys, text: words.join("\n") };
}

await screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], { page: "home" });
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), { open: true });
const set = (key, value) => db.prepare(
  "INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(key, value);
const chats = () => JSON.parse(db.prepare("SELECT value FROM settings WHERE key='native.chats'").get().value).chats;

// A wide window shows the list beside the chat. In a narrow one the chat stays on screen behind
// the list, and every way out of the list works.
const wide = await screen("list-wide", []);
assert(wide.keys.has("bot-0") && wide.keys.has("chat-input") && !wide.keys.has("bot-menu-close"));
for (const [name, open, size] of [
  ["menu-narrow", ["bot-menu"], "700x700"],
]) {
  const menu = await screen(name, open, { size });
  for (const key of ["bot-rail", "bot-menu-close", "chat-input", "bot-tools"]) {
    assert(menu.keys.has(key), `${name}: ${key}`);
  }
  for (const [way, action] of [["close", "bot-menu-close"], ["bot", "bot-0"], ["new", "chat-new"]]) {
    const shut = await screen(`${name}-${way}`, [...open, action], { size });
    assert(!shut.keys.has("bot-menu-close") && shut.keys.has("chat-input"), `${name}: ${way}`);
  }
}

// `.invalid` never resolves (RFC 2606), so no provider is contacted.
set("provider.kind", "ollama");
set("provider.name", "QA");
set("provider.url", "https://vestra-qa.invalid");
set("provider.model", "qa-model");
// Vestra asks its own model, at the address it was chosen for.
const give = (base, model = "qa-model") => db.prepare("UPDATE bots SET model=? WHERE id=0")
  .run(JSON.stringify({ provider: "custom", via: "custom", model, base }));
give("https://vestra-qa.invalid");
const send = (paste) => ["bot-tools", "chat-input", { paste }, "ask"];
const dns = await screen("dns", [...send("BRO"), { wait: 6, key: "chat-input" }, { paste: "newer draft" }]);
assert.match(dns.text, /Could not find vestra-qa\.invalid\./);
assert.doesNotMatch(dns.text, /Dns Failed|os error|chat\/completions/);
assert(dns.keys.has("chat-retry") && dns.keys.has("chat-retry-provider"));
assert.deepEqual(chats()[0].turns, [[true, "BRO"]]);

const again = await screen("dns-again", [...send("BRO 2"), { wait: 6, key: "chat-input" },
  { paste: "newer draft" }, "chat-retry", { wait: 6, key: "chat-input" }]);
assert.match(again.text, /newer draft/);
assert(again.keys.has("chat-retry"));
assert.deepEqual(chats()[0].turns, [[true, "BRO 2"]]);

const indonesian = await screen("dns-id", [...send("BRO 3"), { wait: 6, key: "chat-input" }], { lang: "id" });
assert.match(indonesian.text, /vestra-qa\.invalid tidak ditemukan\./);
assert.match(indonesian.text, /Coba lagi/);

// A provider on this computer that fails once: the second try sends the same words and is answered.
const asked = [];
const server = createServer((request, response) => {
  let body = "";
  request.on("data", (part) => (body += part)).on("end", () => {
    asked.push(JSON.parse(body).messages.at(-1).content);
    const [code, reply] = asked.length === 1
      ? [503, { error: { message: "Busy" } }]
      : [200, { choices: [{ message: { content: "Hello from the mock" } }] }];
    response.writeHead(code, { "content-type": "application/json" }).end(JSON.stringify(reply));
  });
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
set("provider.url", `http://127.0.0.1:${server.address().port}`);
give(`http://127.0.0.1:${server.address().port}`);
const answered = await screen("recovered", [...send("Kenapa langit biru"), { wait: 4, key: "chat-retry" }, { wait: 4, key: "chat-input" }]);
server.close();
assert.equal(asked.length, 2);
assert.equal(asked[0], asked[1]);
assert.match(answered.text, /Hello from the mock/);
assert(!answered.keys.has("chat-retry"));
assert.deepEqual(chats()[0].turns, [[true, "Kenapa langit biru"], [false, "Hello from the mock"]]);

// Tools and a long model name: every control stays inside the composer.
give("https://vestra-qa.invalid", "qa-model-with-a-name-that-is-too-long-for-its-button-2026");
const saved = { chats: chats() };
for (const [name, size] of [["tools-1280", "1280x800"], ["tools-820", "820x700"], ["tools-560", "560x700"]]) {
  const open = size === "560x700" ? ["bot-menu"] : [];
  const tools = await screen(name, [...open, "chat-history", `chat-open-${saved.chats[0].id}`, "bot-tools"], { size });
  const [left, top, width, height] = tools.keys.get("assistant-composer");
  for (const key of ["bot-tools", "design", "chat-model-trigger", "ask"]) {
    const [x, y, w, h] = tools.keys.get(key);
    assert(x >= left && y >= top && x + w <= left + width && y + h <= top + height, `${name}: ${key}`);
  }
  const [x, , w] = tools.keys.get("ask");
  // The composer is at most 680 wide and sits in the middle of its row.
  const right = left + width - Math.max(0, (width - 680) / 2);
  assert(x + w <= right && right - (x + w) < 60, `${name}: Send stays on the right`);
}

// Deleting the last routine leaves My work open with nothing in it. Without an AI the request is
// understood here and waits for its approval.
db.exec("UPDATE bots SET model=NULL");
db.exec("DELETE FROM settings WHERE key LIKE 'provider.%'");
db.exec("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('Check invoice',unixepoch()-86400,0,0)");
await screen("routine", ["chat-input", { paste: "Cek tugas terlambat setiap Senin jam 08.45" }, "ask", "bot-confirm"]);
const job = db.prepare("SELECT id FROM bot_jobs").get().id;
const empty = await screen("work-empty", ["bot-work", `job-delete-${job}`, "job-delete-confirm"]);
assert.match(empty.text, /No work here yet\./);
assert(empty.keys.has("bot-return"));

db.close();
console.log("Vestra Bot recovery test passed");
