// Types everyday requests into the real composer and checks what is shown and saved.
import { DatabaseSync } from "node:sqlite";
import { execFile, execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync, existsSync, cpSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const base = mkdtempSync(resolve("native/target/typed-"));
const run = promisify(execFile);
const workspace = (temp) => join(temp, "com.vestra.productivity.dev", "workspace");
const envOf = (temp, lang) => ({
  ...process.env, APPDATA: temp, LOCALAPPDATA: temp, VESTRA_WORKSPACE_ROOT: workspace(temp), VESTRA_LANG: lang,
});
console.log(base);

const events = (actions) =>
  JSON.stringify(actions.map((a, i) => ({ t: (i + 1) * 0.25, ...(typeof a === "string" ? { key: a } : a) })));
const send = (paste) => ["chat-input", { paste }, "ask"];

const first = join(base, "seed");
writeFileSync(join(base, "seed.json"), events(["welcome-name", { paste: "QA" }, "welcome-go"]));
execFileSync(exe, ["--script", join(base, "seed.json"), "--snap", join(base, "seed.png"), "--scale", "1", "home"],
  { env: envOf(first, "id"), windowsHide: true, timeout: 60000, stdio: "pipe" });
{
  const db = new DatabaseSync(join(workspace(first), ".vestra", "workspace.db"));
  const day = 86400;
  const noon = Math.floor(new Date().setHours(12, 0, 0, 0) / 1000);
  for (const name of ["Alpha", "Toko Online"])
    db.prepare("INSERT INTO projects(name,description,created_at,updated_at) VALUES(?,'',0,0)").run(name);
  const ids = db.prepare("SELECT id FROM projects ORDER BY id").all().map((row) => row.id).slice(-2);
  const task = db.prepare("INSERT INTO tasks(title,project_id,status,priority,due_date,completed_at,created_at,updated_at) VALUES(?,?,?,?,?,?,0,0)");
  task.run("Perbaiki login", ids[0], "in_progress", "urgent", noon - 2 * day, null);
  task.run("Rapat vendor", ids[1], "todo", "medium", noon + day + 7200, null);
  task.run("Rapat tim desain", ids[0], "todo", "low", noon + 4 * day, null);
  task.run("Laporan pajak", ids[1], "todo", "high", noon, null);
  task.run("Kirim invoice Beta", ids[1], "done", "high", noon - day, noon - day);
  db.prepare("INSERT INTO notes(title,body,updated_at) VALUES(?,?,0)").run("Anggaran 2027", "Sewa naik sepuluh persen");
  db.close();
}

/** One request in a workspace of its own, so the requests can run side by side. */
async function ask(name, words, check, { after = [], lang = "id" } = {}) {
  const temp = join(base, name);
  cpSync(first, temp, { recursive: true });
  const json = join(base, name + ".json");
  const image = join(base, name + ".png");
  writeFileSync(json, events([...send(words), ...after]));
  await run(exe, ["--script", json, "--snap", image, "--scale", "1", "assistant"],
    { env: envOf(temp, lang), windowsHide: true, timeout: 60000 });
  assert(existsSync(image), name);
  const db = new DatabaseSync(join(workspace(temp), ".vestra", "workspace.db"));
  const saved = db.prepare("SELECT value FROM settings WHERE key='native.chats'").get();
  const chat = saved && JSON.parse(saved.value).chats[0];
  const out = chat?.outcomes?.at(-1) ?? {};
  const act = chat?.acts?.at(-1);
  try {
    check({ text: chat?.turns.at(-1)[1] ?? "", rows: (out.rows ?? []).join("\n"), out, act, one: (sql) => db.prepare(sql).get() });
    return null;
  } catch (error) {
    return `${name}: ${words}\n  ${error.message.split("\n")[0]}\n  ${JSON.stringify(chat?.turns)} ${JSON.stringify(act)}`;
  } finally {
    db.close();
  }
}

const says = (...parts) => ({ text, rows }) => {
  for (const part of parts) assert.ok((text + "\n" + rows).includes(part), `misses “${part}”`);
};
const status = (one, title) => one(`SELECT status FROM tasks WHERE title='${title}'`).status;
const cases = [
  ["open", "berapa task yang belum selesai", says("4 tugas", "1 telat", "Perbaiki login · Alpha")],
  ["late", "tugas yg telat apa aja", says("1 tugas telat", "Perbaiki login")],
  ["today", "tgas hri ini", says("Laporan pajak")],
  ["tomorrow", "tugas besok", says("Rapat vendor", "besok")],
  ["project", "tugas projek alpha yang blm kelar", says("2 tugas", "Alpha")],
  ["urgent", "TASK URGENT", says("Perbaiki login")],
  ["finished", "apa aja yang gue selesaikan kemarin", says("Kirim invoice Beta")],
  ["none", "tugas urgent di Toko Online", says("Tidak ada tugas yang cocok")],
  ["first", "apa yang harus gue kerjain dulu", says("Mulai dari “Perbaiki login”")],
  ["progress", "gimana progres proyek Toko Online", says("1 dari 3")],
  ["projects", "proyek gue apa aja", says("Alpha", "Toko Online")],
  ["one", "kapan deadline laporan pajak", says("Laporan pajak", "hari ini")],
  ["note", "cari catetan anggarn", says("anggaran")],
  ["no-note", "cari catatan zebra", says("zebra")],
  ["calendar", "jadwal gue besok apa", says("Rapat vendor")],
  ["hello", "halo", says("Hai")],
  ["help", "kamu bisa apa aja?", says("tugas", "catatan")],
  ["which", "pindahin rapat ke jumat", ({ out }) => assert.equal(out.options.length, 2)],
  ["which-pressed", "pindahin rapat ke jumat", ({ act }) => assert.ok(act.kind.Schedule), { after: ["bot-option-0"] }],
  ["new", "ingetin gue bayar listrik lusa jam 9", ({ act, one }) => {
    assert.equal(act.title, "bayar listrik");
    assert.equal(one("SELECT count(*) AS n FROM tasks").n, 5);
  }],
  ["new-saved", "ingetin gue bayar listrik lusa jam 9", ({ one }) => {
    assert.equal(one("SELECT count(*) AS n FROM tasks WHERE title='bayar listrik'").n, 1);
    assert.match(one("SELECT value FROM settings WHERE key='notch.reminders'").value, /bayar listrik/);
  }, { after: ["chat-act-accept-1"] }],
  ["new-undone", "ingetin gue bayar listrik lusa jam 9", ({ one }) => {
    assert.equal(status(one, "bayar listrik"), "cancelled");
    assert.doesNotMatch(one("SELECT value FROM settings WHERE key='notch.reminders'").value, /bayar listrik/);
  }, { after: ["chat-act-accept-1", "chat-act-undo-1"] }],
  ["done", "tandai laporan pajak selesai", ({ one }) => assert.equal(status(one, "Laporan pajak"), "todo")],
  ["done-saved", "tandai laporan pajak selesai", ({ one }) => assert.equal(status(one, "Laporan pajak"), "done"),
    { after: ["chat-act-accept-1"] }],
  ["done-undone", "tandai laporan pajak selesai", ({ one }) => assert.equal(status(one, "Laporan pajak"), "todo"),
    { after: ["chat-act-accept-1", "chat-act-undo-1"] }],
  ["review-saved", "ubah status laporan pajak jadi review", ({ one }) => assert.equal(status(one, "Laporan pajak"), "review"),
    { after: ["chat-act-accept-1"] }],
  ["trash-undone", "hapus tugas rapat vendor", ({ one }) =>
    assert.equal(one("SELECT deleted_at FROM tasks WHERE title='Rapat vendor'").deleted_at, null),
    { after: ["chat-act-accept-1", "chat-act-undo-1"] }],
  ["priority-saved", "ganti prioritas rapat vendor jadi tinggi", ({ one }) =>
    assert.equal(one("SELECT priority FROM tasks WHERE title='Rapat vendor'").priority, "high"), { after: ["chat-act-accept-1"] }],
  ["new-note", "buat catatan ide promo lebaran", ({ one }) =>
    assert.equal(one("SELECT count(*) AS n FROM notes WHERE title='ide promo lebaran'").n, 1), { after: ["chat-act-accept-1"] }],
  ["follow", "berapa tugas hari ini", says("Rapat vendor", "besok"), { after: send("kalo besok?") }],
  ["corrected", "tugas besok eh maksudnya hari ini", says("Laporan pajak", "hari ini")],
  ["time-first", "besok jam 7 pagi ingetin gue sarapan", ({ act }) => assert.equal(act.title, "sarapan")],
  ["english", "which tasks are overdue", says("1 overdue task", "Perbaiki login"), { lang: "en" }],
];

// Four windows at a time is what the computer can carry.
const failed = [];
const queue = [...cases];
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let next = queue.shift(); next; next = queue.shift()) {
    const [name, words, check, options] = next;
    const problem = await ask(name, words, check, options).catch((error) => `${name}: ${error.message}`);
    if (problem) failed.push(problem);
  }
}));
console.log(failed.join("\n"));
assert.equal(failed.length, 0, `${failed.length} of ${cases.length} failed`);
console.log(`${cases.length} typed requests passed`);
