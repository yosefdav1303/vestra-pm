// Presses through reminders and AI routines in a hidden window, with a stand-in for the
// model. Build with `--features dev-install` first. Due times are moved in the test
// workspace, because the app follows the real clock. The three parts have their own
// workspace and model, so they run at the same time.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-routines-"));
console.log(temp);
const rest = (wait) => ({ wait, type: "scroll", x: 640, y: 400, dy: 0 });
const ask = (words) => ["chat-input", { paste: words }, "ask", rest(1.5)];
const orders = (...list) => "\n```vestra\n" + list.map((one) => JSON.stringify(one)).join("\n") + "\n```";

async function standIn() {
  // `say` answers a message in the chat, and gives nothing for the report of a routine.
  const model = { status: 200, calls: [], say: () => undefined };
  const server = createServer((request, response) => {
    let body = "";
    request.on("data", (part) => (body += part)).on("end", () => {
      model.calls.push(JSON.parse(body));
      const content = model.say(model.calls.at(-1).messages.at(-1).content) ?? "Tiga ide:\n\n- Resep cepat\n- Di balik layar\n- Tanya jawab";
      const answer = model.status === 200 ? { choices: [{ message: { content } }] }
        : { error: { message: "internal stack trace 0x51" } };
      response.writeHead(model.status, { "content-type": "application/json" }).end(JSON.stringify(answer));
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  model.base = `http://127.0.0.1:${server.address().port}`;
  model.close = () => server.close();
  return model;
}

// A fresh workspace with its own model, and everything a part needs to press and check.
async function place(part) {
  const home = join(temp, part);
  mkdirSync(home);
  const root = join(home, "com.vestra.productivity.dev", "workspace");
  const log = join(home, "notifications.txt");
  const model = await standIn();
  const { base, calls } = model;
  const screen = async (name, actions, { page = "assistant", size = "1280x800", lang = "id" } = {}) => {
    const file = (ending) => join(home, name + ending);
    const began = Date.now();
    let t = 0;
    const events = actions.map((action) => {
      const { wait = 0.3, ...event } = typeof action === "string" ? { key: action } : action;
      t += wait;
      return { t, ...event };
    });
    writeFileSync(file(".json"), JSON.stringify(events));
    const env = { ...process.env, APPDATA: home, LOCALAPPDATA: home, VESTRA_WORKSPACE_ROOT: root,
      VESTRA_LANG: lang, VESTRA_NOTIFY_LOG: log };
    await promisify(execFile)(exe, ["--script", file(".json"), "--snap", file(".png"), "--tree",
      file(".tree.json"), "--scale", "1", "--size", size, page], { env, windowsHide: true, timeout: 240000 });
    const keys = new Map();
    const words = [];
    (function walk(node) {
      if (node.key) keys.set(node.key, node.bounds);
      for (const text of [node.name, node.value]) if (typeof text === "string") words.push(text);
      for (const child of node.children ?? []) walk(child);
    })(JSON.parse(readFileSync(file(".tree.json"), "utf8")).accessibility);
    console.log(`${part}/${name}`, ((Date.now() - began) / 1000).toFixed(1) + "s");
    return { keys, text: words.join("\n") };
  };
  const told = () => existsSync(log) ? readFileSync(log, "utf8").trim().split("\n").map((line) => JSON.parse(line)) : [];
  await screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], { page: "home" });
  await screen("first-bot", [rest(0.5)]);
  const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), { open: true });
  db.exec("PRAGMA busy_timeout=5000");
  const one = (sql, ...values) => db.prepare(sql).get(...values);
  const run = (sql, ...values) => db.prepare(sql).run(...values);
  const set = (key, value) => run("INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value", key, value);
  for (const [key, value] of [["kind", "ollama"], ["name", "QA"], ["url", base], ["model", "qa-one"]]) set("provider." + key, value);
  const use = (url) => run("UPDATE bots SET model=? WHERE id=0",
    url ? JSON.stringify({ provider: "custom", via: "custom", model: "qa-one", base: url }) : null);
  use(base);
  return { screen, told, model, base, calls, db, one, run, set, use };
}

async function reminders({ screen, told, one, run }) {
  // Reminders: on from the start, three tasks that need attention and three that do not.
  assert.deepEqual({ ...one("SELECT enabled,days,minute,stale FROM bot_reminders WHERE bot=0") },
    { enabled: 1, days: 127, minute: 540, stale: 3 });
  const now = Math.floor(Date.now() / 1000);
  const day = 86400;
  const evening = Math.floor(new Date().setHours(23, 59, 0, 0) / 1000);
  const task = (title, state, due, changed) => Number(run(
    "INSERT INTO tasks(title,status,due_date,created_at,updated_at) VALUES(?,?,?,?,?)", title, state, due, changed, changed).lastInsertRowid);
  const still = task("Susun proposal", "in_progress", null, now - 4 * day - 60);
  const late = task("Kirim invoice", "todo", evening - 2 * day, now - day);
  const today = task("Telepon pemasok", "todo", evening, now - day);
  task("Baru disentuh", "in_progress", null, now - day);
  task("Nanti saja", "todo", evening + 5 * day, now - 9 * day);
  task("Sudah beres", "done", evening - 3 * day, now - 9 * day);
  const remindAgain = () => run("UPDATE bot_reminders SET last='2026-01-01',minute=0,days=127,enabled=1 WHERE bot=0");
  remindAgain();
  await screen("reminded", [rest(1.5)], { page: "home" });
  const reminder = one("SELECT id,sources FROM bot_runs");
  assert.deepEqual(JSON.parse(reminder.sources), [late, today, still]);
  assert.equal(told().length, 1);
  assert.match(told()[0].body, /3 tugas perlu perhatian/);
  await screen("same-day", [rest(1)], { page: "home" });
  assert.equal(told().length, 1);
  assert.equal(one("SELECT COUNT(*) n FROM bot_runs").n, 1);

  // A reminder is no report of the bot: it waits in My work and Today, not in the chat.
  const report = ["bot-work", `report-${reminder.id}`];
  const chat = await screen("reminder-chat", [rest(0.5)]);
  assert(!chat.keys.has(`bot-latest-${reminder.id}`));
  const shown = await screen("reminder-today", [rest(0.5)], { page: "today" });
  assert(shown.keys.has(`remind-later-${still}`), "a task without a date that nobody touched shows in Today");
  const opened = await screen("reminder", [...report, rest(0.5)]);
  for (const words of [/Telat 2 hari/, /Jatuh tempo hari ini/, /Belum disentuh 4 hari/]) assert.match(opened.text, words);
  assert.doesNotMatch(opened.text, /Baru disentuh|Nanti saja|Sudah beres/);
  assert.equal(one("SELECT mark FROM bot_runs").mark, 2, "opening it marks it as read");
  assert.doesNotMatch(opened.text, /Laporan baru/, "a reminder that was read is not new any more");
  const later = await screen("snoozed", [...report, `remind-later-${late}`, rest(0.3)]);
  assert.match(later.text, /Diingatkan lagi besok/);
  assert(!later.keys.has(`remind-later-${late}`));
  const done = await screen("done", [...report, `remind-done-${today}`, rest(0.3)]);
  assert(done.keys.has(`remind-undo-${today}`));
  assert.equal(one("SELECT status FROM tasks WHERE id=?", today).status, "done");
  run("UPDATE tasks SET status='todo',completed_at=NULL WHERE id=?", today);
  await screen("undone", [...report, `remind-done-${today}`, `remind-undo-${today}`, rest(0.3)]);
  assert.equal(one("SELECT status FROM tasks WHERE id=?", today).status, "todo");

  // Typed requests and the settings in My work.
  await screen("typed-off", ask("jangan ingatkan lagi"));
  assert.equal(one("SELECT enabled FROM bot_reminders").enabled, 0);
  await screen("typed-time", ask("ingatkan jam 8 aja"));
  assert.deepEqual({ ...one("SELECT enabled,minute FROM bot_reminders") }, { enabled: 1, minute: 480 });
  await screen("reminder-form", ["bot-work", "remind-edit", rest(0.3)]);
  await screen("reminder-saved", ["bot-work", "remind-edit", "remind-day-5", "remind-day-6", "remind-save", rest(0.3)]);
  assert.equal(one("SELECT days FROM bot_reminders").days, 31);
  await screen("reminder-english", [...report, rest(0.3)], { lang: "en" });
  run("INSERT INTO settings(key,value,updated_at) VALUES('native.theme','light',0) ON CONFLICT(key) DO UPDATE SET value=excluded.value");
  await screen("reminder-light", [...report, rest(0.3)]);
  await screen("reminder-form-light", ["bot-work", "remind-edit", rest(0.3)], { lang: "en" });
  await screen("reminder-narrow", ["bot-menu", "bot-work", `report-${reminder.id}`, rest(0.3)], { size: "560x800" });
}

async function routines({ screen, told, model, base, calls, one, run, set, use }) {
  // An AI routine from chat: it is saved at once, runs nothing yet and can be undone.
  model.say = (prompt) => (/cari berita AI terbaru/.test(prompt) ? "Siap." + orders({ do: "routine", title: "Berita AI",
    topics: ["Berita AI terbaru"], days: ["mon"], time: "08:00", search: ["berita AI terbaru"] })
    : /Setiap hari jam 7 pagi/.test(prompt) ? "Siap, tiap jam 7 pagi." + orders({ do: "routine", title: "Ide konten",
      topics: ["Tulis tiga ide konten"], days: ["daily"], time: "07:00", workspace: false }) : undefined);
  const wanted = ask("Setiap Senin jam 8 cari berita AI terbaru dan ringkas");
  const news = await screen("card-web", wanted);
  for (const words of [/Setiap Senin · 08:00/, /Berita AI terbaru/]) assert.match(news.text, words);
  assert.equal(one("SELECT COUNT(*) n FROM bot_jobs").n, 1);
  await screen("taken-back", ["chat-history", "chat-open-1", "bot-did-undo-1", rest(0.3)]);
  assert.equal(one("SELECT COUNT(*) n FROM bot_jobs").n, 0);
  assert.equal(calls.length, 1);
  await screen("saved", ["chat-history", "chat-new", ...ask("Setiap hari jam 7 pagi tulis tiga ide konten")]);
  const job = one("SELECT id,config FROM bot_jobs");
  assert(job, "one message saves it");
  assert.equal(one("SELECT COUNT(*) n FROM bot_runs").n, 0);
  assert.equal(calls.length, 2);
  model.say = () => undefined;
  calls.length = 0;
  run("INSERT INTO tasks(title,status,created_at,updated_at) VALUES('Rahasia dapur','todo',?,?)", Math.floor(Date.now() / 1000), Math.floor(Date.now() / 1000));
  const due = (id) => {
    const config = JSON.parse(one("SELECT config FROM bot_jobs WHERE id=?", id).config);
    config.start = "2026-01-01";
    run("UPDATE bot_jobs SET config=?,period=NULL WHERE id=?", JSON.stringify(config), id);
    run("UPDATE bot_asks SET started=0,next=0,period=NULL,tries=0 WHERE job=?", id);
  };
  due(job.id);
  await screen("ran", [rest(3)], { page: "home" });
  assert.equal(calls.length, 1);
  assert.match(calls[0].messages.at(-1).content, /tulis tiga ide konten/i);
  assert.doesNotMatch(JSON.stringify(calls[0]), /Rahasia dapur/, "an instruction about nothing here sends nothing");
  assert.equal(told().length, 1);
  await screen("ran-once", [rest(2)], { page: "home" });
  assert.equal(calls.length, 1);
  assert.equal(told().length, 1);
  const answer = one("SELECT id FROM bot_runs WHERE job=? ORDER BY id DESC", job.id);
  await screen("result-chat", ["chat-history", "chat-new", rest(0.3), `bot-latest-${answer.id}`, rest(0.5)]);
  const result = await screen("result", ["bot-work", `report-${answer.id}`, rest(0.3)]);
  assert.match(result.text, /Resep cepat/);
  await screen("result-note", ["bot-work", `report-${answer.id}`, "bot-save", rest(0.3)]);
  assert.equal(one("SELECT COUNT(*) n FROM notes WHERE body LIKE '%Resep cepat%'").n, 1);

  // A failure is reported in plain words, and Try again recovers.
  model.status = 500;
  due(job.id);
  await screen("failed", [rest(3)], { page: "home" });
  const failure = one("SELECT id,body FROM bot_runs WHERE job=? ORDER BY id DESC", job.id);
  assert.doesNotMatch(failure.body, /stack trace|HTTP/);
  model.status = 200;
  const recovered = await screen("recovered", ["bot-work", `report-${failure.id}`, "routine-again", rest(2.5)]);
  assert.match(one("SELECT body FROM bot_runs WHERE job=? ORDER BY id DESC", job.id).body, /Resep cepat/);
  assert.match(recovered.text, /Tulis tiga ide konten/);

  // A lost connection waits for a second try; no model says what to press.
  // Nothing answers at this address. The bot keeps its model, so both name the address.
  const nobody = "http://127.0.0.1:9";
  set("provider.url", nobody);
  use(nobody);
  due(job.id);
  const before = one("SELECT COUNT(*) n FROM bot_runs").n;
  await screen("offline", [rest(4)], { page: "home" });
  assert.equal(one("SELECT COUNT(*) n FROM bot_runs").n, before);
  assert(one("SELECT next FROM bot_asks WHERE job=?", job.id).next > Date.now());
  const waiting = await screen("offline-work", ["bot-work", rest(0.3)]);
  assert.match(waiting.text, /Dicoba lagi jam/);
  set("provider.url", base);
  use(base);
  run("UPDATE bot_asks SET next=0 WHERE job=?", job.id);
  await screen("online", [rest(3)], { page: "home" });
  assert.equal(one("SELECT COUNT(*) n FROM bot_runs").n, before + 1);
  set("provider.url", "");
  use(null);
  due(job.id);
  await screen("no-model", [rest(2)], { page: "home" });
  const missing = one("SELECT id,extra FROM bot_runs WHERE job=? ORDER BY id DESC", job.id);
  const missed = await screen("no-model-report", ["bot-work", `report-${missing.id}`, rest(0.3)]);
  assert(missing.extra.includes("Failed"));
  assert(missed.keys.has("routine-again"));
  set("provider.url", base);
  use(base);
  await screen("work-english", ["bot-work", `report-${answer.id}`, rest(0.3)], { lang: "en" });
  await screen("result-english", ["bot-work", `report-${answer.id}`, "bot-open-chat", rest(0.5)], { lang: "en" });
}

async function form({ screen, model, one }) {
  // The form, a starting point, and managing a routine.
  const form = ["bot-work", "routine-new", "routine-what", { paste: "Buat ringkasan tugas yang selesai minggu ini" }];
  await screen("form", [...form, rest(0.3)]);
  const formed = await screen("form-card", [...form, "routine-continue", rest(0.5)]);
  assert(formed.keys.has("bot-confirm"));
  for (const words of [/qa-one/, /AI dipakai \d+ kali per/, /Vestra harus berjalan/]) assert.match(formed.text, words);
  await screen("form-saved", [...form, "routine-continue", { wait: 0.5, key: "bot-confirm" }, rest(0.5)]);
  const job = one("SELECT id,config FROM bot_jobs");
  assert(JSON.parse(job.config).output.Ask, "a list of open tasks does not answer what was finished");
  await screen("start-news", ["bot-work", "start-news", { paste: "energi surya" }, rest(0.3)]);
  await screen("start-morning", ["bot-work", "start-morning", "routine-continue", { wait: 0.5, key: "bot-confirm" }, rest(0.3)]);
  const local = one("SELECT config FROM bot_jobs ORDER BY id DESC").config;
  assert.equal(JSON.parse(local).output, "Brief", "the morning summary needs no model");
  await screen("paused", ["bot-work", `job-toggle-${job.id}`, rest(0.3)]);
  assert.equal(one("SELECT enabled FROM bot_jobs WHERE id=?", job.id).enabled, 0);
  // The model may ask for a deletion, but only the user's press carries it out.
  model.say = (prompt) => (/hapus rutinitas tugas selesai/.test(prompt) ? "Tekan Hapus kalau yakin." + orders({ do: "delete", routine: job.id }) : undefined);
  const deleting = ask("hapus rutinitas tugas selesai");
  const asks = await screen("chat-delete-asks", ["chat-history", "chat-new", ...deleting]);
  assert(asks.keys.has("bot-did-delete-1") && asks.keys.has("bot-did-keep-1"));
  assert.equal(one("SELECT COUNT(*) n FROM bot_jobs WHERE id=?", job.id).n, 1);
  await screen("chat-delete", ["chat-history", "chat-new", ...deleting, "bot-did-delete-1", rest(0.3)]);
  assert.equal(one("SELECT COUNT(*) n FROM bot_jobs WHERE id=?", job.id).n, 0);

  await screen("work", ["bot-work", rest(0.3)]);
  await screen("work-narrow", ["bot-menu", "bot-work", rest(0.3)], { size: "560x800" });
  await screen("form-english", form, { lang: "en" });
  await screen("card-narrow", ask("Every weekday at 9 draft a standup from my tasks"), { size: "560x800", lang: "en" });
}

const every = { reminders, routines, form };
const only = process.argv.slice(3);
const parts = Object.fromEntries(Object.entries(every).filter(([name]) => !only.length || only.includes(name)));
const ended = await Promise.allSettled(Object.entries(parts).map(async ([name, part]) => {
  const at = await place(name);
  try {
    await part(at);
  } finally {
    at.db.close();
    at.model.close();
  }
}));
const failed = ended.filter((end) => end.status === "rejected");
for (const { reason } of failed) console.error(reason);
assert.equal(failed.length, 0, "every part passes");
console.log("Vestra Bot routines test passed");
