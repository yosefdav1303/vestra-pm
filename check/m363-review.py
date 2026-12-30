"""Synthetic installed Tasks/Make acceptance. No provider or real data."""
import pathlib, sys, json, time, sqlite3, hashlib, shutil, datetime, zipfile, os, ntpath
dbpath=pathlib.Path(sys.argv[1]); phase=sys.argv[2]; root=dbpath.parent.parent
fixtures=pathlib.Path("m1-fixtures").resolve()
db=sqlite3.connect(dbpath,timeout=20);db.row_factory=sqlite3.Row
def get(k):
 r=db.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone()
 return r[0] if r else None
def put(k,v):
 db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def hashfile(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def path_key(p):
 s=str(p)
 if s.startswith("\\\\?\\"):s=s[4:]
 return ntpath.normcase(ntpath.normpath(s))
def ledger():return json.loads(get("native.make.v1") or "[]")
def write_log(v):
 with open("m363-evidence.jsonl","a",encoding="utf8") as f:f.write(json.dumps(v)+"\n")
def no_provider():
 p=pathlib.Path("m1-provider.jsonl")
 assert not p.exists() or not p.read_text().strip(),"unexpected provider access"
source=fixtures/"journal.xlsx";output=fixtures/"journal_fixed.xlsx"
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off"}.items():put(k,v)
 db.execute("INSERT INTO bots(id,name,instructions) VALUES(100,'Finance QA','Synthetic fixture')");db.commit()
 fixtures.mkdir(exist_ok=True);shutil.copyfile("native/src/pages/fixtures/finance_jurnal_kas_error.xlsx",source)
 pathlib.Path("journal.sha").write_text(hashfile(source))
 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",fixtures/"sales.xlsx")
 pathlib.Path("sales.sha").write_text(hashfile(fixtures/"sales.xlsx"))
 pathlib.Path("m363-brief.json").write_text(json.dumps(get("native.morning-brief.state")))
 assert not ledger();print("SEED_PASS");sys.exit(0)
assert hashfile(source)==pathlib.Path("journal.sha").read_text()
if phase not in ("comm_before","markdown","canvas","routine_before","routine_job","routine_pending","routine_open","routine_saved"):no_provider()
else:
 calls=[json.loads(l) for l in pathlib.Path("m1-provider.jsonl").read_text().splitlines()]
 assert calls and all(c.get("expected") for c in calls),calls
rows=ledger(); chats=json.loads(get("native.chats") or '{"chats":[]}')
deeds=[(c,d) for c in chats["chats"] for d in c.get("deeds",[]) if d["title"]=="journal.xlsx"]
waiting=[d for c,d in deeds if d["state"]=="Waiting"]
if phase in ("before","cancel"):
 assert not rows and not output.exists()
 assert len(waiting)==(phase=="before"),waiting
elif phase in ("xlsx","export","source_chat","deleted","task_created","task_done"):
 assert len(rows)==1,rows
 r=rows[0];assert r["id"]>0 and r["format"]=="xlsx" and r["name"]=="journal_fixed.xlsx",r
 assert r["source_sha256"]==hashfile(source) and len(r["review_sha256"])==64
 assert r["bot"]==0 and r["created_at"]>0 and "audited changes" in r["changes"]
 actual=pathlib.Path(r["location"]["External"])
 write_log({"phase":"path_identity_"+phase,"record_path":str(actual),"expected_path":str(output),"make":r})
 assert path_key(actual)==path_key(output),(str(actual),str(output),path_key(actual),path_key(output))
 if output.exists():assert os.path.samefile(actual,output),(str(actual),str(output))
 c=next(c for c in chats["chats"] if c["id"]==r["chat"])
 done=[d for d in c["deeds"] if d["turn"]==r["turn"] and d["state"]=="Done" and isinstance(d["kind"],dict) and "ExcelCopy" in d["kind"]]
 assert len(done)==1,done
 assert path_key(done[0]["kind"]["ExcelCopy"])==path_key(output)
 approved=[d for d in c["deeds"] if d["turn"]==r["turn"] and d["state"]=="Kept" and isinstance(d["kind"],dict) and "Proposed" in d["kind"]]
 assert len(approved)==1
 if phase in ("deleted","task_created","task_done"):
  assert r["removed_at"] is not None and not output.exists()
  assert hashfile(fixtures/"exported.xlsx")==r["output_sha256"],"separate explicit export must remain"
 else:
  assert r["removed_at"] is None and output.is_file()
  assert hashfile(output)==r["output_sha256"]
 if phase=="export":assert hashfile(fixtures/"exported.xlsx")==r["output_sha256"]
 if phase=="source_chat":assert chats["current"]==r["chat"]
 if phase.startswith("task_"):
  found=[dict(t) for t in db.execute("SELECT * FROM tasks WHERE title=?",("Synthetic owned task",))]
  assert len(found)==1,found;t=found[0]
  assert t["owner"]=="Finance QA" and get("native.m2.task_owner."+str(t["id"]))=="100",t
  assert datetime.datetime.fromtimestamp(t["due_date"]).date().isoformat()=="2027-01-15",t
  assert t["status"]==("done" if phase=="task_done" else "todo"),t
  assert get("native.morning-brief.state")==json.loads(pathlib.Path("m363-brief.json").read_text()),"no direct Morning Brief mutation"
  write_log({"task":t})
elif phase in ("chart_waiting","chart_cancel","pptx","chart_source_chat","docx_waiting","docx","comm_before","markdown","canvas","routine_before","routine_job","routine_pending","routine_open","routine_saved"):
 assert rows and rows[0]["format"]=="xlsx" and rows[0]["removed_at"] is not None
 assert hashfile(fixtures/"sales.xlsx")==pathlib.Path("sales.sha").read_text()
 finance=json.loads(get("native.chats.bot.100") or '{"chats":[]}' )
 charts=[(c,d) for c in finance["chats"] for d in c.get("deeds",[]) if d["title"]=="Sales forecast" and d["state"]=="Waiting"]
 assert len(charts)==int(phase in ("chart_waiting","docx_waiting")),charts
 formats=[r["format"] for r in rows if r["removed_at"] is None]
 expected={"chart_waiting":[],"chart_cancel":[],"pptx":["pptx"],"chart_source_chat":["pptx","docx"],"docx_waiting":["pptx"],"docx":["pptx","docx"],"comm_before":["pptx","docx"],"markdown":["pptx","docx","markdown"],"canvas":["pptx","docx","markdown","canvas"],**{x:["pptx","docx","markdown","canvas"] for x in ("routine_before","routine_job","routine_pending","routine_open","routine_saved")}}[phase]
 assert formats==expected,(formats,expected)
 for r in rows[1:]:
  if r["format"] in ("markdown","canvas"):continue
  assert r["source"]=="sales.xlsx" and r["source_sha256"]==hashfile(fixtures/"sales.xlsx")
  assert r["bot"]==100 and len(r["review_sha256"])==64 and r["created_at"]>0
  target=root/"Exports"/r["location"]["Managed"]
  assert target.is_file() and hashfile(target)==r["output_sha256"]
  with zipfile.ZipFile(target) as z:assert z.testzip() is None
  shutil.copyfile(target,pathlib.Path("m363-output-"+r["format"]+"-"+str(r["id"])+"."+r["format"]))
  chat=next(c for c in finance["chats"] if c["id"]==r["chat"])
  candidates=[d for d in chat["deeds"] if d["turn"]==r["turn"] and d["state"]=="Done" and isinstance(d["kind"],dict)]
  kind="PresentationCopy" if r["format"]=="pptx" else "ChartDocumentCopy"
  assert sum(kind in d["kind"] for d in candidates)==1,candidates
 if phase=="chart_source_chat":
  pptx=next(r for r in rows if r["format"]=="pptx")
  assert finance["current"]==pptx["chat"],(finance["current"],pptx["chat"])
 if phase in ("markdown","canvas","routine_before","routine_job","routine_pending","routine_open","routine_saved"):
  md=next(r for r in rows if r["format"]=="markdown")
  assert md["bot"]==100
  target=root/"Exports"/md["location"]["Managed"]
  assert hashfile(target)==md["output_sha256"] and "M363_SYNTHETIC_REPORT" in target.read_text(encoding="utf8")
  shutil.copyfile(target,pathlib.Path("m363-output-markdown.md"))
 if phase in ("canvas","routine_before","routine_job","routine_pending","routine_open","routine_saved"):
  canvas=next(r for r in rows if r["format"]=="canvas")
  assert canvas["bot"]==100
  cid=canvas["location"]["Canvas"]
  assert db.execute("SELECT count(*) FROM canvases WHERE id=?",(cid,)).fetchone()[0]==1
  assert db.execute("SELECT count(*) FROM canvas_items WHERE canvas_id=?",(cid,)).fetchone()[0]>=2
 if phase.startswith("routine_"):
  tasks=[dict(t) for t in db.execute("SELECT * FROM tasks WHERE deleted_at IS NULL")]
  assert len(tasks)==2 and sum(t["title"]=="Overdue synthetic routine invoice" and t["status"]=="todo" for t in tasks)==1,tasks
  jobs=[dict(j) for j in db.execute("SELECT * FROM bot_jobs")]
  runs=[dict(r) for r in db.execute("SELECT * FROM bot_runs WHERE job IS NOT NULL")]
  if phase=="routine_before":assert not jobs and not runs,(jobs,runs)
  else:
   assert len(jobs)==1 and jobs[0]["bot"]==0 and jobs[0]["enabled"],jobs
   if phase=="routine_job":assert not runs,runs
   else:
    assert len(runs)==1 and runs[0]["job"]==jobs[0]["id"] and runs[0]["bot"]==0,runs
    run=runs[0];assert "Overdue synthetic routine invoice" in run["body"],run
    if phase=="routine_saved":
     assert run["status"]=="saved" and run["note"] is not None,run
     note=db.execute("SELECT body FROM notes WHERE id=?",(run["note"],)).fetchone()
     assert note and "Overdue synthetic routine invoice" in note[0]
    else:assert run["status"]=="pending" and run["note"] is None,run
  write_log({"phase":"routine_projection_"+phase,"tasks":tasks,"jobs":jobs,"runs":runs})
else:raise ValueError(phase)
write_log({"phase":phase,"source_sha256":hashfile(source),"make":rows,"waiting":len(waiting)})
print("PASS",phase)
