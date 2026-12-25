import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bots-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);
function screen(name, actions, page = "assistant") {
  console.log(name);
  const json = join(temp, name + ".json");
  const image = join(temp, name + ".png");
  const events = actions.map((a, i) => ({
    t: (i + 1) * 0.25,
    ...(typeof a === "string" ? {key: a} : a)
  }));
  writeFileSync(json, JSON.stringify(events));
  try { execFileSync(exe, ["--script", json, "--snap", image, "--scale", "1", page],
    {env, windowsHide:true,timeout:60000,stdio:"pipe"}); } catch(error) { throw new Error(error.stderr?.toString() || error.message); }
  assert(existsSync(image), name);
}
screen("home", ["welcome-name", {paste:"QA"}, "welcome-go"], "home");
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), {open:true});
const one = sql => db.prepare(sql).get();
assert.equal(one("SELECT count(*) AS n FROM bots").n, 1);
db.exec("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('Check invoice',unixepoch()-86400,0,0)");
const send = paste => ["chat-input", {paste}, "ask"];
const count = table => one("SELECT count(*) AS n FROM "+table).n;
const history = (bot = 0) => JSON.parse(db.prepare("SELECT value FROM settings WHERE key=?")
    .get("native.chats"+(bot ? ".bot."+bot : "")).value).chats[0];
// The answer and the task buttons under it, which hold the titles.
const shown = () => [history().turns.at(-1)[1], ...(history().outcomes.at(-1)?.rows ?? [])].join("\n");

screen("welcome", ["app-switch","switch-bot"], "home");
screen("examples", ["bot-example-1"]);
assert.equal(count("bot_jobs"),0);
screen("review", send("Which tasks are overdue?"));
assert.match(shown(),/Check invoice/);
assert.equal(count("bot_jobs"),0);

screen("proposal", ["chat-history", "chat-open-1", ...send("Lakukan setiap Senin jam 08.45"),"bot-preview"]);
assert.match(history().outcomes.at(-1).preview,/Check invoice/);
assert.equal(count("bot_jobs"),0);
screen("cancel", ["chat-history", "chat-open-1", "bot-cancel"]);
assert.equal(count("bot_jobs"),0);
screen("scheduled", [...send("Cek tugas terlambat setiap Senin jam 08.45"),"bot-confirm"]);
screen("repeat", send("Cek tugas terlambat setiap Senin jam 08.45"));
assert.equal(history().outcomes.at(-1).pending,false);
assert.equal(count("bot_jobs"),1);
assert.equal(one("SELECT enabled FROM bot_jobs").enabled,1);
screen("work", ["bot-work","job-try-1"]);
const id = one("SELECT id FROM bot_runs ORDER BY id DESC").id;
assert.match(one("SELECT body FROM bot_runs WHERE id="+id).body,/Check invoice/);
screen("follow", ["bot-work","report-"+id,"bot-follow-up","bot-task-title",{paste:"Call accounting"},"bot-task-confirm"]);
assert.match(one("SELECT description FROM tasks WHERE title='Call accounting'").description,/Check invoice/);
assert.equal(count("tasks"),2);
screen("saved",["bot-work","report-"+id,"bot-save"]);
assert.ok(one("SELECT note FROM bot_runs WHERE id="+id).note);
screen("new", ["bot-add","bot-name",{paste:"Rani"},"bot-instructions",{paste:"Summarize tasks"},"bot-create"]);
assert.equal(one("SELECT name FROM bots WHERE id=1").name,"Rani");
assert.equal(count("bot_jobs"),1);
screen("watch", ["bot-1",...send("Pantau kalau tenggat Check invoice mundur"),"bot-confirm"]);
assert.equal(count("bot_jobs"),2);
db.exec("UPDATE tasks SET due_date=unixepoch()+3600 WHERE title='Check invoice'");
screen("changed", ["bot-1","bot-work"]);
assert.match(one("SELECT body FROM bot_runs WHERE bot=1").body,/Check invoice/);
screen("chat", ["bot-1",...send("/task Check stock")]);
const chat=history(1);
assert.match(chat.turns[0][1],/Check stock/);
assert.equal(count("tasks"),2);
screen("accepted", ["bot-1","chat-history", "chat-open-"+chat.id,"chat-act-accept-1"]);
assert.equal(one("SELECT count(*) AS n FROM tasks WHERE title='Check stock'").n,1);
screen("undone", ["bot-1","chat-history", "chat-open-"+chat.id,"chat-act-undo-1"]);
assert.equal(one("SELECT status FROM tasks WHERE title='Check stock'").status,"cancelled");
screen("meeting",send("Take follow-ups from these notes:\n- Send a quote\n- Book tickets"));
assert.equal(history().drafts.length,1);
const meeting=history().id;
screen("select",["chat-history", "chat-open-"+meeting,"bot-select-1-1","bot-create-1"]);
assert.equal(count("tasks"),4);
screen("local",send("Cari di catatanku invoice, jangan cari di web"));
assert.equal(history().outcomes[0].query,null);
assert.ok(history().outcomes[0].sources.length);
screen("private",send("Cari di web harga untuk klien internal"));
assert.equal(history().outcomes[0].query,"");
screen("confirm-web",send("What is the latest SQLite version?"));
assert.equal(history().outcomes[0].pending,true);
screen("back", ["bot-back","app-switch","switch-bot","bot-1","bot-work","job-toggle-"+one("SELECT id FROM bot_jobs WHERE bot=1").id,"bot-back"]);
assert.equal(one("SELECT enabled FROM bot_jobs WHERE bot=1").enabled,0);
assert.equal(one("SELECT enabled FROM bot_jobs WHERE bot=0").enabled,1);
db.close();
console.log("Vestra Dev smoke test passed");
