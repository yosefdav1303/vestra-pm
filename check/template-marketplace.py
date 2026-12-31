"""Independent synthetic installed Canvas template oracle; no real user data."""
import copy,hashlib,json,pathlib,sqlite3,sys,time
dbp=pathlib.Path(sys.argv[1]);phase=sys.argv[2]
assert dbp.is_file()
root=dbp.parent.parent
db=sqlite3.connect(dbp,timeout=20);db.row_factory=sqlite3.Row
def q(sql,args=()):return db.execute(sql,args).fetchall()
def exists(table):return bool(q("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",(table,)))
def settings(k,v):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def turns(k):
    raw=q("SELECT value FROM settings WHERE key=?",(k,))
    return [t for c in json.loads(raw[0][0]).get("chats",[]) for t in c.get("turns",[])] if raw else []
def compact(d):return json.dumps(d,separators=(",",":"),ensure_ascii=False)
def digest(d):return hashlib.sha256(compact(d).encode("utf8")).hexdigest()
template={"nodes":[
 {"id":1,"label":"File suffix (sample only)","kind":{"type":"Trigger","source":"File","pattern":".txt"}},
 {"id":2,"label":"Transform · Trim","kind":{"type":"Transform","operation":"Trim","value":""}},
 {"id":3,"label":"Preview Note","kind":{"type":"Action","output":"Note","title":"Prepared text note"}}
],"edges":[{"from":1,"to":2,"route":"Next"},{"from":2,"to":3,"route":"Next"}],"hop_limit":32,"timeout_ms":30000}
edited=copy.deepcopy(template);edited["nodes"][1]["kind"]["operation"]="Uppercase"
original=copy.deepcopy(template);original["nodes"][2]["label"]="SYNTHETIC_EXISTING_CANVAS_ORIGINAL"
title="Template: File text to Note"
hist={"native.chats":[[True,"TEMPLATE synthetic history 0"],[False,"TEMPLATE prior answer 0"]],
      "native.chats.bot.100":[[True,"TEMPLATE restricted history 100"],[False,"TEMPLATE restricted answer 100"]]}
tables=["canvas_workflow_live_runs","canvas_workflow_trigger_configs","canvas_workflow_trigger_batches","canvas_workflow_launch_intents","canvas_workflow_trigger_holds","notes","tasks","bot_jobs","bot_runs"]
def counts():
    return {t:q(f"SELECT count(*) FROM {t}")[0][0] if exists(t) else 0 for t in tables}
def canvases():return [list(r) for r in q("SELECT id,name FROM canvases ORDER BY id")]
def graphs():return [list(r) for r in q("SELECT canvas_id,revision,definition FROM canvas_workflows ORDER BY canvas_id")] if exists("canvas_workflows") else []
statefile=pathlib.Path("template-oracle-state.json")
if phase=="digest":
    print(digest(template));sys.exit(0)
if phase=="seed":
    assert not exists("canvas_template_installs") or not q("SELECT 1 FROM canvas_template_installs")
    assert canvases() and not graphs(), "fresh disposable original Canvas expected"
    old=canvases()[0][0]
    db.execute("CREATE TABLE IF NOT EXISTS canvas_workflows (canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE, revision INTEGER NOT NULL CHECK(revision>0), definition TEXT NOT NULL)")
    db.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(?,1,?)",(old,compact(original)))
    now=int(time.time())
    project=db.execute("INSERT INTO projects(name,description,status,created_at,updated_at) VALUES(?,?,?, ?,?)",("Synthetic restricted project","","active",now,now)).lastrowid
    db.execute("INSERT INTO bots(id,name,instructions,project) VALUES(100,'Restricted QA','Synthetic scoped bot',?)",(project,))
    for k,v in {"template.marketplace.synthetic":"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.learns":"ask"}.items():settings(k,v)
    for k,history in hist.items():settings(k,json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic template QA","folder":"","turns":history}],"archived":[],"current":1}))
    db.commit()
    statefile.write_text(json.dumps({"old":old,"canvases":canvases(),"graphs":graphs(),"counts":counts(),"project":project}),encoding="utf8")
    print("PASS fresh installer synthetic seed, independent original graph and restricted bot")
else:
    s=json.loads(statefile.read_text(encoding="utf8"));assert q("SELECT value FROM settings WHERE key='template.marketplace.synthetic'")[0][0]=="1"
    for k,t in hist.items():assert turns(k)==t,(k,turns(k))
    assert counts()==s["counts"],(counts(),s["counts"])
    assert q("SELECT project FROM bots WHERE id=100")[0][0]==s["project"]
    log=pathlib.Path("skill-model.jsonl");assert not log.exists() or not log.read_text(encoding="utf8").strip(),"template must never access model"
    old_ids={r[0] for r in s["canvases"]};assert [r for r in canvases() if r[0] in old_ids]==s["canvases"]
    assert [r for r in graphs() if r[0] in old_ids]==s["graphs"]
    new=[r for r in canvases() if r[0] not in old_ids]
    receipt=[dict(r) for r in q("SELECT template_id,canvas_id,owner_bot,graph_digest FROM canvas_template_installs")] if exists("canvas_template_installs") else []
    if phase=="before":
        assert not new and not receipt,(new,receipt)
    elif phase in ("installed","edited"):
        assert len(new)==1 and new[0][1]==title and len(receipt)==1,(new,receipt)
        cid=new[0][0];expected=template if phase=="installed" else edited;rev=1 if phase=="installed" else 2
        assert receipt==[{"template_id":"file-note","canvas_id":cid,"owner_bot":0,"graph_digest":digest(template)}],receipt
        row=q("SELECT revision,definition FROM canvas_workflows WHERE canvas_id=?",(cid,))
        assert len(row)==1 and row[0][0]==rev and json.loads(row[0][1])==expected,(list(row[0]),expected)
        assert len(graphs())==len(s["graphs"])+1
        pathlib.Path(f"template-canvas-{cid}-v{rev}.json").write_text(row[0][1],encoding="utf8")
    else:raise ValueError(phase)
    with open("template-oracle.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"phase":phase,"new":new,"receipt":receipt,"original_unchanged":True,"histories_unchanged":True,"counts":counts(),"provider_calls":0})+"\n")
    print("PASS",phase,"local new Canvas",len(new),"original/history unchanged, no provider/trigger/run")
