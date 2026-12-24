import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-brief-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);

function screen(name, actions, page = "assistant") {
  console.log(name);
  const script = join(temp, name + ".json");
  const image = join(temp, name + ".png");
  writeFileSync(script, JSON.stringify(actions.map((action, index) => ({
    t: (index + 1) * 0.25,
    ...(typeof action === "string" ? { key: action } : action),
  }))));
  execFileSync(exe, ["--script", script, "--snap", image, "--size", "1200x1450", "--scale", "1", page],
    { env, windowsHide: true, timeout: 60000, stdio: "pipe" });
  assert(existsSync(image), name);
}

screen("home", ["welcome-name", { paste: "QA" }, "welcome-go"], "home");
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), { open: true });
const one = sql => db.prepare(sql).get();
const count = table => one("SELECT count(*) AS n FROM " + table).n;
const history = () => JSON.parse(one("SELECT value FROM settings WHERE key='native.chats.bot.1'").value).chats[0];
const send = paste => ["bot-1", "chat-input", { paste }, "ask"];
const risk = "Cek proyek yang terancam terlambat, cari penyebabnya dari rapat terakhir, buat tindak lanjut dan siapkan update buat tim.";

db.exec(`
  INSERT INTO projects(id,name,created_at,updated_at) VALUES(1,'Toko',0,0),(2,'Toko',0,0);
  INSERT INTO tasks(id,title,project_id,due_date,created_at,updated_at) VALUES
    (1,'Review costs',1,unixepoch()-86400,0,0),
    (2,'Private invoice',2,unixepoch()-86400,0,0),
    (3,'Client meeting',1,unixepoch()+86400,0,0),
    (4,'Call vendor',1,NULL,0,0);
  INSERT INTO notes(id,title,project_id,body,updated_at) VALUES
    (1,'Meeting',1,'Decision: Request two bids
Blocker: Quote missing
## Actions
- Request a quote
- Update budget
- Call vendor',unixepoch()),
    (2,'Meeting',2,'Decision: Private invoice
- [ ] Send private records',unixepoch());`);
screen("scoped-bot", ["bot-add", "bot-name", { paste: "Rani" }, "bot-scope", "bot-project-1", "bot-create"]);
assert.equal(one("SELECT project FROM bots WHERE id=1").project, 1);
screen("risk", [...send(risk), "bot-steps-0"]);
const chat = history();
const reopen = ["bot-1", "chat-history", "chat-open-" + chat.id];
assert.equal(chat.drafts.length, 1);
assert.equal(chat.drafts[0].project, 1);
assert.match(chat.drafts[0].brief.body, /Quote missing/);
assert.doesNotMatch(JSON.stringify(chat), /Private invoice|private records/);
assert.deepEqual(chat.drafts[0].items.map(item => item.selected), [true, true, false]);
assert.deepEqual(chat.drafts[0].items[2].existing, [4]);
assert.equal(count("tasks"), 4);
assert.equal(count("meeting_tasks"), 0);
assert.equal(count("notes"), 2);

db.exec("UPDATE notes SET body=replace(body,'Quote missing','Quote pending') WHERE id=1");
screen("stale", [...reopen, "bot-create-1"]);
assert.equal(count("tasks"), 4);
screen("approve", [...reopen, "bot-refresh-1", "bot-select-1-1", "bot-create-1"]);
assert.equal(count("tasks"), 5);
assert.equal(count("meeting_tasks"), 1);
assert.equal(one("SELECT title FROM tasks JOIN meeting_tasks ON tasks.id=task_id WHERE note_id=1").title, "Request a quote");
assert.equal(history().drafts[0].state.Created.length, 1);
assert.match(history().drafts[0].brief.body, /Quote pending/);

screen("repeat", send(risk));
assert.deepEqual(history().drafts[0].items.map(item => item.selected), [false, true, false]);
assert.equal(count("tasks"), 5);
screen("meeting", send("Prepare for tomorrow’s client meeting"));
const meeting = history();
assert.equal(meeting.drafts[0].brief.event, 3);
assert.match(meeting.drafts[0].brief.body, /Request two bids/);
assert.doesNotMatch(JSON.stringify(meeting), /Private invoice|private records/);
assert.equal(count("notes"), 2);
screen("save", ["bot-1", "chat-history", "chat-open-" + meeting.id, "bot-save-1"]);
const saved = one("SELECT body,project_id,parent_id FROM notes WHERE id=3");
assert.equal(saved.project_id, 1);
assert.equal(saved.parent_id, 1);
assert.match(saved.body, /vestra-note:1/);
assert.match(saved.body, /TSK-003/);
assert.equal(count("bot_jobs"), 0);
assert.equal(count("tasks"), 5);
db.close();
console.log("Project risk and meeting brief checks passed");
