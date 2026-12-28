import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bots-isolation-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
const env = { ...process.env, APPDATA:temp, VESTRA_WORKSPACE_ROOT:root, VESTRA_LANG:"en" };
console.log(temp);
const send = paste => ["chat-input", {paste}, "ask"];
async function screen(name,steps,page = "assistant") {
  const keys=new Set();
  console.log(name);
  const file = join(temp,name);
  writeFileSync(file+".json", JSON.stringify(steps.map((step,i)=>({
    t:(i+1)*0.2, ...(typeof step==="string" ? {key:step} : step)
  }))));
  await promisify(execFile)(exe, ["--script",file+".json","--snap",file+".png","--tree",file+".tree.json","--scale","1",page],
    {env,windowsHide:true,timeout:75000});
  (function walk(node) {
    if (node.key) keys.add(node.key);
    for (const child of node.children ?? []) walk(child);
  })(JSON.parse(readFileSync(file+".tree.json","utf8")).accessibility);
  return keys;
}

// A local provider fixture records exactly what the native client sends.
const calls = [];
const endpoint = createServer(async(req,res)=>{
  let payload="";
  for await(const chunk of req) payload+=chunk.toString();
  const body=JSON.parse(payload);
  const who=body.messages[0].content.includes("ALPHA_RULE")?"Rani":"Budi";
  const asked=body.messages.at(-1).content;
  calls.push({who,body,url:req.url});
  // The search it wants names the user's own project.
  const wanted=asked.includes("What should the report cover")&&!asked.includes("did not allow");
  const content=wanted?"```vestra\n"+JSON.stringify({do:"search",words:["Amber internal report"]})+"\n```":"Reply to "+who;
  const reply=JSON.stringify({choices:[{message:{role:"assistant",content}}]});
  res.writeHead(200,{"Content-Type":"application/json"});
  setTimeout(()=>res.end(reply),who==="Rani"?100:1);
});
await new Promise(resolve=>endpoint.listen(0,"127.0.0.1",resolve));
try {
  await screen("home",["welcome-name",{paste:"QA"},"welcome-go"],"home");
  const db=new DatabaseSync(join(root,".vestra","workspace.db"));
  const set=(key,value)=>db.prepare("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,1)").run(key,value);
  set("ai.choice","");
  set("provider.kind","ollama");
  set("provider.url","http://127.0.0.1:"+endpoint.address().port);
  set("provider.model","contract-test");
  db.exec("INSERT INTO projects(id,name,created_at,updated_at) VALUES(101,'Amber',1,1),(102,'Blue',1,1)");
  db.exec("INSERT INTO bots(id,name,instructions,project) VALUES(5,'Rani','ALPHA_RULE',101),(6,'Budi','BETA_RULE',102)");
  // Bots made after the upgrade start without a model, so each one is given its own.
  db.prepare("UPDATE bots SET model=? WHERE id IN (5,6)").run(JSON.stringify({provider:"custom",via:"custom",model:"contract-test",base:"http://127.0.0.1:"+endpoint.address().port}));
  db.exec("INSERT INTO notes(title,body,updated_at,project_id) VALUES('Forecast','ALPHA_SOURCE',1,101),('Forecast','BETA_SOURCE',1,102),('Confidential','LOCAL_ONLY',1,101)");
  set("assistant.project_memory.bot.5",JSON.stringify([{id:"a",projectId:101,text:"ALPHA_MEMORY"},{id:"b",projectId:102,text:"NEVER_ALLOW"}]));
  set("assistant.project_memory.bot.6",JSON.stringify([{id:"c",projectId:102,text:"BETA_MEMORY"}]));
  const history=bot=>JSON.parse(db.prepare("SELECT value FROM settings WHERE key=?").get("native.chats.bot."+bot).value).chats;
  await screen("private",["bot-5",...send("Cari di catatanku Confidential, jangan pakai internet")]);
  assert.equal(calls.length,0);
  await screen("parallel",[
    "bot-5","chat-history", "chat-open-1",...send("Explain the forecast in one sentence"),
    "bot-6","chat-input",{paste:"Describe the forecast"},"bot-5","bot-6","ask",
    ...Array(22).fill("chat-input")
  ]);
  assert.equal(calls.length,2);
  for (const [name,yes,no,id] of [["Rani","ALPHA","BETA",5],["Budi","BETA","ALPHA",6]]) {
    const call=calls.find(c=>c.who===name);
    assert.equal(call.url,"/v1/chat/completions");
    const text=JSON.stringify(call.body);
    for(const tag of ["RULE","SOURCE","MEMORY"])assert.ok(text.includes(yes+"_"+tag),text);
    for(const secret of [no+"_","NEVER_ALLOW","LOCAL_ONLY"])assert.ok(!text.includes(secret),text);
    // The titles of its own project go along, so it knows what there is. Another bot's do not.
    assert.equal(text.includes("Confidential"),name==="Rani",text);
    assert.equal(history(id)[0].turns.at(-1)[1],"Reply to "+name);
  }
  // Words from the workspace wait for the user before they go to a search page.
  const guard=["bot-5","chat-history","chat-new",...send("What should the report cover?"),{t:5,type:"move",x:1,y:1}];
  const waits=await screen("web-guard",guard);
  assert.ok(waits.has("bot-allow-yes")&&waits.has("bot-allow-no"));
  const previous=calls.length;
  await screen("web-refused",[...guard,{t:5.4,key:"bot-allow-no"},{t:9,type:"move",x:1,y:1}]);
  assert.match(calls.at(-1).body.messages.at(-1).content,/did not allow this web search: Amber internal report/);
  assert.equal(calls.length,previous+2);
  assert.equal(history(5).find(chat=>chat.turns.length===2&&/the report cover/.test(chat.turns[0][1])&&/Reply to Rani/.test(chat.turns[1][1]))!==undefined,true);
  db.close();
  console.log("Bot isolation passed with a local provider fixture");
} finally {
  endpoint.close();
  endpoint.closeAllConnections();
}
