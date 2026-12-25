import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import assert from "node:assert/strict";

const cli = process.argv.slice(2);
if (!cli[0]) throw new Error("Supply the path to a V1 Dev build.");
const old = resolve(cli[0]);
const current = resolve(cli[1] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bots-upgrade-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: "en" };
console.log(temp);
function run(name, steps, { exe = current, size = "1180x760", page = "assistant", scale = "1" } = {}) {
  console.log(name);
  const file = join(temp, name);
  const events = steps.map((step, i) => ({ t:(i+1)*0.25, ...(typeof step === "string" ? {key:step} : step) }));
  writeFileSync(file + ".json", JSON.stringify(events));
  try {
    execFileSync(exe, ["--script", file + ".json", "--snap", file + ".png", "--scale", scale, "--size", size, page],
      {env, windowsHide:true, timeout:60000, stdio:"pipe"});
  } catch(error) {
    throw new Error(error.stderr?.toString() || error.message);
  }
}

run("original", ["welcome-name", {paste:"QA"}, "welcome-go"], {exe:old,page:"home"});
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), {open:true});
const rows = sql => db.prepare(sql).all();
const setting = (key,value) => db.prepare("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,unixepoch())").run(key,value);
assert.equal(rows("SELECT * FROM pragma_table_info('bot_runs') WHERE name='sources'").length,0);
const legacy = JSON.stringify({folders:["Weekly"], chats:[{id:1,title:"Rani report",folder:"Weekly",turns:[[true,"Hello"],[false,"Welcome"]]}]});
setting("native.chats.bot.1",legacy);
setting("native.language","id");
setting("native.theme","light");
db.exec("INSERT INTO bots(id,name,instructions,daily,hour,watch,last_day) VALUES(1,'Rani','Only overdue tasks',1,7,1,date('now','localtime')), (2,'Oni','',0,8,0,NULL)");
db.exec("INSERT INTO tasks(id,title,due_date,created_at,updated_at) VALUES(300,'Survey',unixepoch()+86400,1,1)");
db.exec("INSERT INTO bot_deadlines(bot,task,due,title) SELECT 1,id,due_date,title FROM tasks WHERE id=300");
db.exec("INSERT INTO bot_runs(bot,title,body,at) VALUES(1,'Old report','Survey',1)");
const snapshot = () => ({
  bots:rows("SELECT id,name,instructions FROM bots"),
  runs:rows("SELECT bot,title,body,at,status FROM bot_runs"),
  chats:rows("SELECT key,value FROM settings WHERE key LIKE 'native.chats%'")
});
const before = snapshot();
const narrow = {size:"760x620"};
run("narrow", [], narrow);
assert.deepEqual(snapshot(),before);
const jobs = () => rows("SELECT id,bot,config,enabled,period FROM bot_jobs ORDER BY id");
const migrated = jobs();
assert.equal(migrated.length,2);
assert.ok(migrated.every(job=>job.bot===1 && job.enabled===1));
assert.ok(migrated.some(job=>JSON.parse(job.config).trigger.Regular?.[1]===420));
assert.equal(rows("SELECT * FROM bot_job_deadlines WHERE task=300").length,1);
run("second", ["bot-menu","bot-1","bot-menu","bot-work"], narrow);
assert.deepEqual(snapshot(),before);
assert.deepEqual(jobs(),migrated);
run("history", ["bot-1","chat-history", "chat-open-1"]);
assert.deepEqual(snapshot(),before);
run("proposal", ["chat-input",{paste:"Tiap pagi siapin prioritas gue."},{type:"key",name:"Enter"}],{...narrow,scale:"1.25"});
const chats = JSON.parse(rows("SELECT value FROM settings WHERE key='native.chats'")[0].value).chats;
assert.ok(chats[0].outcomes[0].pending);
assert.equal(chats[0].outcomes[0].job.trigger.Regular[1],null);
assert.deepEqual(jobs(),migrated);
run("preview", ["bot-menu","chat-history", "chat-open-1","bot-preview","bot-cancel"], narrow);
assert.deepEqual(jobs(),migrated);
db.close();
console.log("V1 upgrade and Indonesian UI passed");
