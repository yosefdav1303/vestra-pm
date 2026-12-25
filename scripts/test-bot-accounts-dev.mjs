// Connects AI accounts by pressing the real buttons, with a fake npm, registry and connector on
// this computer: no account, no download. Build with `--features dev-install` first.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";
import { put } from "./fake-ai/place.mjs";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const only = process.argv[3];
const temp = mkdtempSync(resolve("native/target/bot-accounts-"));
const CODEX = "@agentclientprotocol/codex-acp";
const CLAUDE = "@agentclientprotocol/claude-agent-acp";
const TALL = "1280x1500";
console.log(temp);

/** One person's computer: an own data folder, programs and network. */
class Computer {
  constructor(name) {
    this.name = name;
    this.place = join(temp, name);
    this.data = join(this.place, "com.vestra.productivity.dev");
    this.root = join(this.data, "workspace");
    this.ai = join(this.data, "ai");
    this.newest = {};
    mkdirSync(join(this.place, "bin"), { recursive: true });
    writeFileSync(join(this.place, "bin", "npm.cmd"), `@node "${resolve("scripts/fake-ai/npm.mjs")}" %*\r\n`);
  }
  async open() {
    this.server = createServer((request, response) => {
      const version = this.newest[decodeURIComponent(request.url).slice(1).replace("/latest", "")];
      response.writeHead(version ? 200 : 404).end(JSON.stringify({ version }));
    });
    await new Promise((done) => this.server.listen(0, "127.0.0.1", done));
    this.port = this.server.address().port;
    await this.screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], { page: "home" });
    this.db = new DatabaseSync(join(this.root, ".vestra", "workspace.db"), { open: true });
    return this;
  }
  close() {
    this.server?.close();
    this.db?.close();
  }
  plan(plan) {
    writeFileSync(join(this.place, "plan.json"), JSON.stringify(plan));
  }
  /** A connector that is already on this computer, signed in unless `out`. */
  has(name, version, about, { whole = true, out = false } = {}) {
    const claude = name === CLAUDE;
    put(join(this.ai, claude ? "claude" : "chatgpt"), name, version, { place: this.place, ...about }, whole);
    if (!out) writeFileSync(join(this.place, claude ? "claude-in" : "chatgpt-in"), "");
  }
  version(name) {
    const file = join(this.ai, name === CLAUDE ? "claude" : "chatgpt", "node_modules", name, "package.json");
    return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")).version : null;
  }
  lines(name) {
    const file = join(this.place, name);
    return existsSync(file) ? readFileSync(file, "utf8").trim().split("\n") : [];
  }
  setting(key, value) {
    if (value === undefined) return this.db.prepare("SELECT value FROM settings WHERE key=?").get(key)?.value;
    this.db.prepare("INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(key, value);
  }
  async screen(name, actions, { page = "settings", size = TALL, lang = "id" } = {}) {
    console.log(this.name, name);
    const file = (ending) => join(this.place, name + ending);
    let t = 0;
    const events = actions.map((action) => {
      const { wait = 0.4, ...event } = typeof action === "string" ? { key: action } : action;
      t += wait;
      return { t, ...event };
    });
    writeFileSync(file(".json"), JSON.stringify(events));
    const path = [join(this.place, "bin"), dirname(process.execPath), join(process.env.SystemRoot, "System32")];
    const env = { ...process.env, APPDATA: this.place, LOCALAPPDATA: this.place, USERPROFILE: this.place,
      VESTRA_WORKSPACE_ROOT: this.root, VESTRA_LANG: lang, PATH: path.join(";"), Path: path.join(";"), FAKE_AI: this.place,
      VESTRA_OPEN_LOG: join(this.place, "opened.log"), npm_config_registry: `http://127.0.0.1:${this.port}` };
    await promisify(execFile)(exe, ["--script", file(".json"), "--snap", file(".png"), "--tree", file(".tree.json"),
      "--scale", "1", "--fps", "20", "--size", size, page], { env, windowsHide: true, timeout: 300000 });
    const keys = new Set();
    const words = [];
    (function walk(node) {
      if (node.key) keys.add(node.key);
      for (const text of [node.name, node.value]) if (typeof text === "string") words.push(text);
      for (const child of node.children ?? []) walk(child);
    })(JSON.parse(readFileSync(file(".tree.json"), "utf8")).accessibility);
    return { keys, text: words.join("\n") };
  }
}

const AI = "set-nav-6";
const later = (wait) => ({ wait, key: AI });
/** Waits until a part of the page is there, however busy this computer is. */
const see = (key, seconds = 60, wait) => ({ type: "move", key, wait_s: seconds, ...(wait && { wait }) });
const ask = (words) => ["chat-input", { paste: words }, "ask", { wait: 6, key: "chat-input" }];
const two = { any: { models: ["gpt-a", "gpt-b"] } };

const tests = {
  // One press downloads, repairs a cut download by itself, signs in and serves every bot.
  async press(c) {
    c.newest[CODEX] = "2.17.0";
    const before = await c.screen("before", [AI]);
    assert(before.keys.has("ai-connect-chatgpt") && !before.keys.has("ai-stop"));
    assert.match(before.text, /Pakai akun ChatGPT yang sudah kamu punya/);
    c.plan({ ...two, cut: 1 });
    const done = await c.screen("done", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-chat-chatgpt", 120)]);
    assert.deepEqual(c.lines("npm.log"), [`${CODEX}@2.17.0`, `${CODEX}@2.17.0`]);
    assert.deepEqual(c.lines("opened.log"), ["https://example.invalid/sign-in"], "one sign-in page");
    assert.equal(c.setting("ai.choice"), "chatgpt:subscription");
    assert.match(done.text, /Terhubung[\s\S]*Bawaan[\s\S]*Semua bot sudah bisa memakainya/);
    assert(done.keys.has("ai-chat-chatgpt") && !done.keys.has("ai-connect-chatgpt"));
    const picker = await c.screen("picker", [{ wait: 6, key: "chat-model-trigger" }], { page: "assistant", size: "1280x800" });
    assert.match(picker.text, /gpt-b/);
    const said = await c.screen("said", ask("Apa arti saldo?"), { page: "assistant", size: "1280x800" });
    assert.match(said.text, /Answer from gpt-a/);
  },
  // An older Vestra left a folder without the provider's program, and the page repairs it.
  async half(c) {
    c.has(CODEX, "2.12.1", { models: ["gpt-a"] }, { whole: false, out: true });
    const found = await c.screen("found", [AI, see("ai-connect-chatgpt")]);
    assert.match(found.text, /Unduhan terakhir belum selesai/);
    assert.match(found.text, /Perlu dicek/);
    c.plan(two);
    const done = await c.screen("done", [AI, { wait: 1, key: "ai-connect-chatgpt" }, see("ai-chat-chatgpt", 120)]);
    assert.match(done.text, /Terhubung dengan akun ChatGPT kamu/);
    assert.equal(c.version(CODEX), "2.12.1", "without a registry the release named in the code is used");
  },
  // A download that never completes says so in one sentence, and the next press continues.
  async cut(c) {
    c.plan({ ...two, cut: 9 });
    const failed = await c.screen("failed", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-trouble-chatgpt", 120)]);
    assert.match(failed.text, /Unduhannya belum selesai/);
    assert.doesNotMatch(failed.text, /node:|at |Error/);
    assert(failed.keys.has("ai-connect-chatgpt"));
    assert.equal(c.version(CODEX), null);
    c.plan({ offline: true });
    const offline = await c.screen("offline", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-trouble-chatgpt", 120)]);
    assert.match(offline.text, /Tidak ada koneksi internet/);
    c.plan(two);
    const done = await c.screen("done", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-chat-chatgpt", 120)]);
    assert.match(done.text, /Terhubung dengan akun ChatGPT kamu/);
  },
  // The card is busy from the press on, and Cancel leaves it ready for the next one.
  async cancel(c) {
    c.plan({ any: { models: ["gpt-a"], login: "hang" } });
    const pressed = await c.screen("pressed", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-cancel-chatgpt", 1, 0.2)]);
    assert(!pressed.keys.has("ai-connect-chatgpt"));
    const waiting = await c.screen("waiting", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, see("ai-cancel-chatgpt", 5, 12)]);
    assert(!waiting.keys.has("ai-connect-chatgpt"));
    assert.match(waiting.text, /browser/);
    const back = await c.screen("back", [AI, { key: "ai-connect-chatgpt", wait_s: 20 }, { wait: 8, key: "ai-cancel-chatgpt", wait_s: 5 }, see("ai-connect-chatgpt", 30)]);
    assert(back.keys.has("ai-connect-chatgpt") && !back.keys.has("ai-trouble-chatgpt"));
    assert.equal(c.setting("ai.choice"), undefined);
  },
  // New models arrive with a newer connector. One that does not start never replaces the old one.
  async update(c) {
    c.has(CODEX, "2.12.1", { models: ["gpt-a"] });
    c.setting("ai.choice", "chatgpt:subscription");
    c.setting("ai.subscription.model.chatgpt", "gpt-a");
    c.setting("ai.updates", "false");
    c.newest[CODEX] = "2.17.0";
    c.plan({ "2.17.0": { models: ["gpt-b", "gpt-a"] }, "2.18.0": { models: ["gpt-c"], broken: true } });
    const offered = await c.screen("offered", [AI, see("ai-update-chatgpt")]);
    assert.match(offered.text, /Ada versi yang lebih baru/);
    assert.equal(c.version(CODEX), "2.12.1", "nothing is downloaded while automatic updates are off");
    const fresh = await c.screen("fresh", [AI, { wait: 5, key: "ai-look", wait_s: 30 }, later(16)]);
    assert.match(fresh.text, /Model baru: gpt-b/);
    assert.equal(c.version(CODEX), "2.17.0");
    assert.equal(c.setting("ai.subscription.model.chatgpt"), "gpt-a", "the user's choice stays");
    c.newest[CODEX] = "2.18.0";
    const kept = await c.screen("kept", [AI, { wait: 5, key: "ai-look", wait_s: 30 }, later(16)]);
    assert.match(kept.text, /Versi barunya tidak jalan/);
    assert.equal(c.version(CODEX), "2.17.0");
    assert.equal(c.setting("ai.refused.chatgpt"), "2.18.0");
    const said = await c.screen("said", ask("Apa arti saldo?"), { page: "assistant", size: "1280x800" });
    assert.match(said.text, /Answer from gpt-a/);
    c.server.close();
    const quiet = await c.screen("quiet", [AI, { wait: 5, key: "ai-look", wait_s: 30 }, later(8)]);
    assert.match(quiet.text, /Tidak bisa mengecek model baru/);
    assert.match(quiet.text, /Terhubung dengan akun ChatGPT kamu/);
  },
  // Nobody has to press anything: the daily look brings the newer connector while the chat is open.
  async alone(c) {
    c.has(CODEX, "2.12.1", { models: ["gpt-a"] });
    c.setting("ai.choice", "chatgpt:subscription");
    c.newest[CODEX] = "2.17.0";
    c.plan({ "2.17.0": { models: ["gpt-b", "gpt-a"] } });
    const picker = await c.screen("picker", [{ wait: 24, key: "chat-model-trigger" }], { page: "assistant", size: "1280x800" });
    assert.equal(c.version(CODEX), "2.17.0");
    assert.match(picker.text, /gpt-b · ChatGPT · Baru/);
    // The next version waits for next week.
    c.newest[CODEX] = "2.18.0";
    c.setting("ai.looked.chatgpt", "1");
    const waits = await c.screen("waits", [AI, see("ai-update-chatgpt")]);
    assert.match(waits.text, /Ada versi yang lebih baru/);
    assert.equal(c.version(CODEX), "2.17.0");
  },
  // A model that is gone is named, and no other one answers in its place.
  async gone(c) {
    c.has(CODEX, "2.12.1", { models: ["gpt-b"] });
    c.setting("ai.choice", "chatgpt:subscription");
    c.setting("ai.subscription.model.chatgpt", "gpt-old");
    const page = await c.screen("page", [AI, later(6)]);
    assert.match(page.text, /sudah tidak tersedia/);
    const said = await c.screen("said", ask("Apa arti saldo?"), { page: "assistant", size: "1280x800" });
    assert.match(said.text, /Model gpt-old sudah tidak tersedia/);
    assert.doesNotMatch(said.text, /Answer from/);
    assert.deepEqual(c.lines("asked.log"), []);
  },
  // Two accounts: the second waits, and a signed-out default keeps its place and says what to do.
  async pair(c) {
    c.has(CODEX, "2.12.1", { models: ["gpt-a"] });
    c.has(CLAUDE, "0.113.0", { models: ["claude-a", "claude-b"], options: true });
    c.setting("ai.choice", "chatgpt:subscription");
    const both = await c.screen("both", [AI, see("ai-account-claude"), later(3)]);
    assert(both.keys.has("ai-account-claude") && !both.keys.has("ai-account-chatgpt"));
    rmSync(join(c.place, "chatgpt-in"));
    const out = await c.screen("out", [AI, later(7)]);
    assert.match(out.text, /Belum login\. Tekan Hubungkan/);
    assert.match(out.text, /Perlu dicek/);
    assert.equal(c.setting("ai.choice"), "chatgpt:subscription");
    const said = await c.screen("said", [{ wait: 6, key: "chat-input" }, { paste: "Apa arti saldo?" }, "ask", see("chat-connect-now", 20)],
      { page: "assistant", size: "1280x800" });
    assert.doesNotMatch(said.text, /Answer from/);
    assert(said.keys.has("chat-connect-now"), "the chat leads to Settings");
    await c.screen("claude", [AI, { wait: 2, key: "ai-account-claude", wait_s: 40 }, { wait: 0.6, key: "ai-pick-ai.subscription.model.claude-claude-b" }, later(1)]);
    assert.equal(c.setting("ai.choice"), "claude:subscription");
    const now = await c.screen("now", ask("Apa arti saldo?"), { page: "assistant", size: "1280x800" });
    assert.match(now.text, /Answer from claude-b/);
    await c.screen("off", [AI, { wait: 2, key: "ai-stop", wait_s: 40 }, later(1)]);
    const none = await c.screen("none", [{ wait: 5, key: "chat-input" }], { page: "assistant", size: "1280x800" });
    assert.match(none.text, /Pilih model/);
  },
  // How the page looks, for the eye.
  async looks(c) {
    c.has(CODEX, "2.12.1", { models: ["GPT-5.5", "GPT-5.5 mini", "GPT-5.4", "GPT-5.4 mini"] });
    c.setting("ai.choice", "chatgpt:subscription");
    for (const [theme, lang] of [["dark", "id"], ["light", "en"]]) {
      c.setting("native.theme", theme);
      for (const size of [TALL, "760x1700"]) await c.screen(`page-${theme}-${size}`, [AI, "ai-key-open-claude", later(6)], { lang, size });
    }
    c.plan({ slow: 30000 });
    await c.screen("loading", [AI, "ai-connect-claude", later(5)], { lang: "en" });
  },
};

const names = Object.keys(tests).filter((name) => !only || only.split(",").includes(name));
const failed = [];
/** Three at a time, because each waits far more than it works. */
await Promise.all(Array.from({ length: 3 }, async () => {
  for (let name; (name = names.shift()); ) {
    const computer = new Computer(name);
    try {
      await tests[name](await computer.open());
      console.log(name, "passed");
    } catch (error) {
      failed.push(name);
      console.error(name, "FAILED", error.message);
    } finally {
      computer.close();
    }
  }
}));
if (failed.length) {
  console.error("Failed: " + failed.join(", "));
  process.exit(1);
}
console.log("Vestra Bot account test passed");
