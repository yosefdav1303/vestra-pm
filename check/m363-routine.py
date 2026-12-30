"""Exact installed #363 actual local routine -> Tasks review, no real data/provider."""
import pathlib,sys,json,sqlite3,time,datetime
db=sqlite3.connect(sys.argv[1],timeout=20);db.row_factory=sqlite3.Row;phase=sys.argv[2]
def get(k):
 r=db.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone();return r[0] if r else None
def put(k,v):
 db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def rows(t):return [dict(r) for r in db.execute("SELECT * FROM "+t)]
def emit(x):
 with open("m363-routine-evidence.jsonl","a",encoding="utf8") as f:f.write(json.dumps(x)+"\n")
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off","bot.learns":"off"}.items():put(k,v)
 db.commit();assert not rows("tasks") and not rows("bot_jobs") and not rows("bot_runs")
else:
 p=pathlib.Path("m1-provider.jsonl");assert not p.exists() or not p.read_text().strip(),"local routine unexpectedly dispatched provider"
 tasks=rows("tasks");jobs=rows("bot_jobs");runs=[r for r in rows("bot_runs") if r["job"] is not None]
 assert len(tasks)==1,tasks;t=tasks[0]
 assert t["title"]=="Overdue synthetic routine invoice" and t["status"]=="todo" and get("native.m2.task_owner."+str(t["id"]))=="user",t
 assert datetime.datetime.fromtimestamp(t["due_date"]).date().isoformat()=="2025-01-01",t
 assert not get("native.make.v1"),"local routine without an export must not fabricate a Make receipt"
 if phase in ("made_task","before_approve"):
  assert not jobs and not runs,(jobs,runs)
  if phase=="before_approve":
   saved=json.loads(get("native.chats"));chat=next(c for c in saved["chats"] if c["id"]==saved["current"])
   assert any(o.get("pending") and o.get("job") for o in chat.get("outcomes",[])),chat
 else:
  assert len(jobs)==1 and jobs[0]["bot"]==0 and jobs[0]["enabled"],jobs
  if phase=="job_saved":assert not runs,runs
  else:
   assert len(runs)==1 and runs[0]["job"]==jobs[0]["id"] and runs[0]["bot"]==0,runs
   run=runs[0];assert "Overdue synthetic routine invoice" in run["body"],run
   if phase=="run_saved":
    assert run["status"]=="saved" and run["note"] is not None,run
    note=db.execute("SELECT body FROM notes WHERE id=?",(run["note"],)).fetchone()
    assert note and "Overdue synthetic routine invoice" in note[0]
   elif phase in ("run_pending","run_open"):
    assert run["status"]=="pending" and run["note"] is None,run
   else:raise ValueError(phase)
 emit({"phase":phase,"task":t,"jobs":jobs,"runs":runs})
print("PASS",phase)
