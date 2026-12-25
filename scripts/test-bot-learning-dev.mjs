// Teaches a bot through the window and checks what leaves the app. Build with
// `--features dev-install` first. The receiver judges requests, so a lucky answer proves nothing.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-learning-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
console.log(temp);

async function screen(name, actions, { page = "assistant", size = "1280x800", lang = "id", files = [] } = {}) {
  console.log(name);
  const file = (ending) => join(temp, name + ending);
  let t = 0;
  const events = actions.map((action) => {
    const { wait = 0.3, ...event } = typeof action === "string" ? { key: action } : action;
    t += wait;
    return { t, ...event };
  });
  writeFileSync(file(".json"), JSON.stringify(events));
  const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: lang,
    VESTRA_PICK_PATHS: files.join("|") };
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

const csv = (name, rows) => {
  const path = join(temp, name);
  writeFileSync(path, "id,reference,date,amount\n" + rows.join("\n"));
  return path;
};
const setA = [
  csv("bank-a.csv", ["A1,R11,2026-12-01,100", "A2,,2026-12-02,200"]),
  csv("book-a.csv", ["X1,R11,2026-12-01,100", "X2,R12,2026-12-02,200"]),
];
const setB = [
  csv("bank-b.csv", ["B1,R31,2026-12-11,310", "B2,,2026-12-12,450", "B3,,2026-12-13,600", "B4,R99,2026-12-14,720"]),
  csv("book-b.csv", ["Y1,R31,2026-12-11,310", "Y2,R32,2026-12-12,450", "Y3,R33,2026-12-13,600",
    "Y4,R34,2026-12-13,600", "Y5,R35,2026-12-14,720"]),
];
const RULE = "Cocokkan nomor referensi lebih dulu";
const block = "```vestra-skill\n" + JSON.stringify({
  name: "Rekonsiliasi transaksi", purpose: "Cara mencocokkan bank dan buku",
  triggers: ["rekonsiliasi dua berkas"], steps: [RULE],
  limits: ["Tanggal dan nominal hanya saat referensi kosong"], stops: ["Ada lebih dari satu kandidat"],
}) + "\n```";

const calls = [];
let slow = 0;
const server = createServer((request, response) => {
  let body = "";
  request.on("data", (part) => (body += part)).on("end", () => {
    const { model, messages } = JSON.parse(body);
    const call = { model, system: messages[0].content, all: body };
    calls.push(call);
    const content = call.system.includes("vestra-skill") ? "A2 cocok dengan X2.\n\n" + block : "Selesai diperiksa.";
    setTimeout(() => response.writeHead(200, { "content-type": "application/json" })
      .end(JSON.stringify({ choices: [{ message: { content } }] })), slow);
  });
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

try {
  await screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], { page: "home" });
  const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), { open: true });
  const base = `http://127.0.0.1:${server.address().port}`;
  const set = (key, value) => db.prepare(
    "INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value").run(key, value);
  for (const [key, value] of [["kind", "ollama"], ["name", "QA"], ["url", base], ["model", "qa-one"]]) set("provider." + key, value);
  const give = (id, model) => db.prepare("UPDATE bots SET model=? WHERE id=?")
    .run(JSON.stringify({ provider: "custom", via: "custom", model, base }), id);
  for (const name of ["Treasury QA", "Manager QA"]) await screen("add-" + name[0], ["bot-add", "bot-name", { paste: name }, "bot-create"]);
  give(1, "qa-one");
  give(2, "qa-one");

  const ask = (words) => ["bot-tools", "chat-attach", "chat-input", { paste: words }, "ask"];
  const down = { type: "scroll", x: 1040, y: 700, dy: -900 };
  // The skills stand below the built-in switches.
  const toSkills = { type: "scroll", x: 1040, y: 700, dy: -500 };
  const reply = { wait: 3, key: "chat-input" };
  const FIRST = "Rekonsiliasi kedua berkas ini";
  const last = () => calls.at(-1);

  // Empty state, then a request in flight: the face, the step, the clock and Stop.
  await screen("empty", ["bot-1"]);
  slow = 20000;
  const running = await screen("running", ["bot-1", ...ask(FIRST), { wait: 1.5, key: "chat-input" }], { files: setA });
  for (const key of ["bot-working", "bot-process", "bot-process-steps", "bot-stop"]) assert(running.keys.has(key), key);
  assert.match(running.text, /Menunggu qa-one/);
  assert.match(running.text, /bank-a\.csv/);
  const stopped = await screen("stopped", ["bot-1", ...ask(FIRST), { wait: 1.5, key: "bot-stop" }], { files: setA });
  assert(!stopped.keys.has("bot-working"));
  slow = 0;

  // Set A, a correction, and the proposal it drafts.
  const proposal = await screen("proposal", ["bot-1", ...ask(FIRST), reply,
    { paste: "Untuk rekonsiliasi, pakai nomor referensi dulu. Hanya kalau referensi bank kosong, gunakan tanggal dan nominal. Kalau kandidatnya lebih dari satu, minta aku periksa." },
    "ask", reply], { files: setA });
  assert(last().system.includes("vestra-skill"));
  const skill = db.prepare("SELECT id,active FROM bot_skills WHERE bot=1").get();
  assert(skill && skill.active === null, "a draft is stored and not in force");
  assert(proposal.keys.has(`skill-save-${skill.id}-1`));
  assert.doesNotMatch(proposal.text, /vestra-skill/);

  // Before approval a new chat works without it.
  await screen("before", ["bot-1", ...ask(FIRST), reply], { files: setB });
  assert(!last().all.includes(RULE));

  await screen("profile-draft", ["bot-1", "bot-profile", toSkills, { wait: 0.6, key: "skill-open-" + skill.id }]);
  await screen("approved", ["bot-1", "bot-profile", toSkills, { wait: 0.6, key: "skill-open-" + skill.id }, down, { wait: 0.6, key: `skill-save-${skill.id}-1` }]);
  assert.equal(db.prepare("SELECT active FROM bot_skills WHERE id=?").get(skill.id).active, 1);

  // Every call below starts the app again. Set B with another model uses the skill and no set A data.
  give(1, "qa-two");
  const applied = await screen("applied", ["bot-1", ...ask(FIRST), reply], { files: setB });
  assert.equal(last().model, "qa-two");
  assert(last().system.includes(RULE) && last().all.includes("B4,R99"));
  assert(!/A1,R11|bank-a\.csv/.test(last().all));
  assert.match(applied.text, /Rekonsiliasi transaksi · versi 1/);
  assert.match(applied.text, /Selesai dalam/);

  // Controls: another bot and a paused skill send nothing of it.
  await screen("other-bot", ["bot-2", ...ask(FIRST), reply], { files: setB });
  assert(!last().all.includes(RULE));
  await screen("paused", ["bot-1", "bot-profile", toSkills, { wait: 0.6, key: "skill-toggle-" + skill.id }]);
  await screen("paused-ask", ["bot-1", ...ask(FIRST), reply], { files: setB });
  assert(!last().all.includes(RULE));
  assert.equal(calls.length, 8);

  // A new bot follows the default from Settings. With the default off there is no AI to ask, so
  // it compares here and the user writes the skill in the chat.
  const COMPARE = "Bandingkan kedua berkas ini";
  await screen("add-A", ["bot-add", "bot-name", { paste: "Audit QA" }, "bot-create"]);
  await screen("default", ["bot-3", ...ask("Tulis satu kalimat pembuka untuk laporan")]);
  assert.equal(last().model, "qa-one");
  assert.equal(calls.length, 9);
  set("ai.choice", "off");
  const local = await screen("local", ["bot-3", ...ask(COMPARE), reply], { files: setA });
  assert(local.keys.has("skill-write"), "a local result offers to write a skill");
  const explained = ["bot-3", ...ask(COMPARE), reply, { paste: "Cocokkan nomor referensi dulu. Kalau kosong, pakai tanggal dan nominal" },
    "ask", { wait: 1, key: "skill-write" }];
  const form = await screen("local-form", [...explained, { wait: 0.6, key: "skill-name" }], { files: setA });
  assert.match(form.text, /Cocokkan nomor referensi dulu\nKalau kosong, pakai tanggal dan nominal/);
  assert(form.text.includes(COMPARE), "the request becomes the trigger");
  const written = await screen("local-draft", [...explained, { wait: 0.6, key: "skill-name" }, { paste: "Pencocokan bukti" },
    "skill-field-3", { paste: "Kandidat lebih dari satu" }, "skill-update"], { files: setA });
  const own = db.prepare("SELECT id,active FROM bot_skills WHERE bot=3").get();
  assert(own && own.active === null, "the user's own skill waits for approval too");
  assert(written.keys.has(`skill-save-${own.id}-1`) && written.keys.has(`skill-discard-${own.id}-1`));
  assert.match(written.text, /Ditulis olehmu/);
  await screen("local-approved", ["bot-3", "bot-profile", toSkills, { wait: 0.6, key: "skill-open-" + own.id }, down, { wait: 0.6, key: `skill-save-${own.id}-1` }]);
  assert.equal(db.prepare("SELECT active FROM bot_skills WHERE id=?").get(own.id).active, 1);
  const kept = await screen("local-kept", ["bot-3", ...ask(COMPARE), reply], { files: setB });
  assert.match(kept.text, /Perbandingan proposal/);
  assert.match(kept.text, /Keahlian memandu AI/);
  assert.equal(calls.length, 9, "without an AI nothing is sent");
  give(3, "qa-one");
  await screen("local-model", ["bot-3", ...ask(COMPARE), reply], { files: setB });
  assert(last().system.includes("Cocokkan nomor referensi dulu") && !/A1,R11/.test(last().all));

  // A fact from the user's own words waits for approval, then reaches this bot only.
  const FACT = "rekening utama dipegang tim keuangan";
  const send = (words) => ["chat-input", { paste: words }, "ask"];
  const waiting = await screen("fact", ["bot-1", ...send("Ingat bahwa " + FACT + "."), reply]);
  assert(waiting.keys.has("bot-facts-review"));
  await screen("fact-before", ["bot-1", ...send("Jelaskan arti saldo"), reply]);
  assert(!last().all.includes(FACT));
  const facts = db.prepare("SELECT value FROM settings WHERE key='assistant.memory_proposals.bot.1'").get();
  const fact = JSON.parse(facts.value)[0].id;
  await screen("fact-approved", ["bot-1", "bot-facts-review", { ...down, dy: -1500 }, { wait: 0.6, key: "bot-fact-approve-" + fact }]);
  await screen("fact-after", ["bot-1", ...send("Jelaskan arti saldo"), reply]);
  assert(last().system.includes(FACT));
  await screen("fact-other", ["bot-2", ...send("Jelaskan arti saldo"), reply]);
  assert(!last().all.includes(FACT));

  // Profile, conversations and the model list, wide and narrow.
  await screen("profile", ["bot-1", "bot-profile", "bot-animal-deer", "bot-motion-still", "bot-create"]);
  assert.deepEqual({ ...db.prepare("SELECT animal,motion FROM bots WHERE id=1").get() }, { animal: "deer", motion: "still" });
  await screen("profile-open", ["bot-profile"]);
  const history = await screen("history", ["bot-1", "chat-history", "chat-find", { paste: "tidak-ada" }]);
  assert.match(history.text, /Tidak ada percakapan yang cocok/);
  await screen("models", ["bot-1", "chat-model-trigger"]);
  await screen("narrow", ["bot-profile"], { size: "560x700" });
  await screen("narrow-chat", ["bot-menu"], { size: "560x700" });
  db.close();
} finally {
  server.close();
}
console.log("Vestra Bot learning test passed");
