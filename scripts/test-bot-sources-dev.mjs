import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-sources-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);

function screen(name, actions, page = "assistant") {
  console.log(name);
  const path = join(temp, name);
  const steps = actions.map((a, i) => ({ t: (i + 1) / 4, ...(typeof a === "string" ? { key: a } : a) }));
  writeFileSync(path + ".json", JSON.stringify(steps));
  try {
    execFileSync(exe, [
      "--script", path + ".json", "--tree", path + ".tree.json", "--snap", path + ".png",
      "--size", "1280x900", "--scale", "1", page,
    ], { env, windowsHide: true, timeout: 60000, stdio: "pipe" });
  } catch (error) {
    throw new Error(error.stderr?.toString() || error.message);
  }
  return readFileSync(path + ".tree.json", "utf8");
}

screen("welcome", ["welcome-name", { paste: "QA" }, "welcome-go"], "home");
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"));
db.exec(`
  INSERT INTO projects (id, name, created_at, updated_at) VALUES
    (41, 'Toko', 1, 1), (42, 'Toko', 1, 1);
  INSERT INTO bots (id, name, instructions, project) VALUES (1, 'Rani', '', 41);
  INSERT INTO notes (id, title, body, project_id, updated_at, folder, deleted_at) VALUES
    (101, 'Review', 'Agenda
Keputusan: desain biru pada 5 Mei', 41, 1767225600, 'Inbox', NULL),
    (102, 'Review', 'Keputusan: desain terbatas', 42, 1767225601, 'Inbox', NULL),
    (103, 'Review', 'Keputusan: desain arsip', 41, 1767225602, 'Archive', NULL),
    (104, 'Review', 'Keputusan: desain terhapus', 41, 1767225603, 'Inbox', 1767225604);
  INSERT INTO tasks (title, project_id, created_at, updated_at) VALUES ('desain tugas', 41, 1, 1);
`);
const send = paste => ["chat-input", { paste }, "ask"];
function localChat(bot = 1) {
  const key = bot ? "native.chats.bot." + bot : "native.chats";
  const { value } = db.prepare("SELECT value FROM settings WHERE key = ?").get(key);
  const chat = JSON.parse(value).chats[0];
  assert.equal(chat.outcomes[0].query, null);
  assert.equal(chat.outcomes[0].pending, false);
  assert.doesNotMatch(JSON.stringify(chat), /desain (terbatas|arsip|terhapus|tugas)/);
  return chat;
}

const ask = "Cari keputusan terakhir soal desain di proyek Toko.";
screen("duplicate", send(ask));
const ambiguous = localChat(0);
assert.deepEqual(ambiguous.outcomes[0].sources, []);
assert.match(ambiguous.turns[1][1], /#41/);
assert.match(ambiguous.turns[1][1], /#42/);

const results = screen("scoped", ["bot-1", ...send("Cari di catatanku, jangan cari di web")]);
const scoped = localChat();
assert.deepEqual(scoped.outcomes[0].sources, [{ NoteAt: [101, 1, 1767225600] }]);
assert.match(results, /result-1-0/);
assert.doesNotMatch(results, /desain (terbatas|arsip|terhapus|tugas)/);
screen("decision", ["bot-1", ...send(ask)]);
const decision = localChat();
assert.deepEqual(decision.outcomes[0].sources[0], { NoteAt: [101, 2, 1767225600] });
assert.equal(decision.outcomes[0].evidence[0].kind, "Decision");
const openResult = ["bot-1", "chat-history", "chat-open-" + decision.id];
const note = screen("note", [...openResult, "result-1-0"]);
assert.match(note, /note-doc-101/);
// The page opens on the line the answer came from: the caret is in that block, not in the first.
const spots = new Map();
(function walk(node) {
  if (node.key && node.bounds) spots.set(node.key, node.bounds);
  for (const child of node.children ?? []) walk(child);
})(JSON.parse(note).accessibility);
assert.equal(spots.get("block-goal")[1], spots.get("block-1")[1]);
assert(spots.get("block-goal")[1] > spots.get("note-body")[1]);

db.exec("UPDATE notes SET project_id = 42 WHERE id = 101");
const revoked = screen("revoked", openResult);
assert.match(revoked, /Source unavailable/);
assert.doesNotMatch(revoked, /desain biru|result-1-0/);

mkdirSync(join(root, "Files"), { recursive: true });
writeFileSync(join(root, "Files", "report.txt"), "Terms\nInvoice 2471");
db.exec(`
  INSERT INTO file_assets (id, name, relative_path, project_id, created_at, updated_at)
    VALUES (81, 'report.txt', 'Files/report.txt', 41, 1, 1767225600)
`);
screen("files", ["bot-1", ...send("Search files for invoice, do not use the internet"), { t: 2, key: "chat-input" }]);
const file = localChat().outcomes[0];
assert.deepEqual(file.sources, [{ File: 81 }]);
assert.equal(file.evidence[0].excerpt, "Invoice 2471");
assert.equal(file.evidence[0].line, 2);

const a = join(temp, "Proposal A.txt");
const b = join(temp, "Proposal B.txt");
writeFileSync(a, "Deadline 2 Mei 2027\nBiaya Rp 2.500.000");
writeFileSync(b, "Deadline 7 Mei 2027");
env.VESTRA_PICK_PATHS = [a, b].join("|");
screen("compare", ["bot-tools", "chat-attach", ...send("Baca dua proposal ini, bandingkan deadline dan biaya.")]);
const comparison = localChat(0);
assert.equal(comparison.outcomes[0].comparison, true);
assert.match(comparison.turns[1][1], /2 Mei 2027[\s\S]*2\.500\.000[\s\S]*7 Mei 2027[\s\S]*Not found/);
const details = screen("lines", ["chat-history", "chat-open-" + comparison.id, "result-1-0", "bot-save-result-1"]);
assert.match(details, /Hide source lines/);
assert.equal(db.prepare("SELECT body FROM notes WHERE title = 'Proposal comparison'").get().body, comparison.turns[1][1]);
assert.equal(db.prepare("SELECT COUNT(*) AS n FROM bot_jobs").get().n, 0);
db.close();
console.log("Vestra Dev local evidence checks passed");
