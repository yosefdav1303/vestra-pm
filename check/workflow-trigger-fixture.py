"""Actual installed scheduler/trigger UAT oracle. Only synthetic private markers."""
import sqlite3,pathlib,json,sys,hashlib,time
root=pathlib.Path(sys.argv[1]);phase=sys.argv[2];case=sys.argv[3];watch=pathlib.Path(sys.argv[4]);extra=sys.argv[5] if len(sys.argv)>5 else ""
db=sqlite3.connect(root/".vestra"/"workspace.db",timeout=5);db.row_factory=sqlite3.Row
def one(q,args=()):return db.execute(q,args).fetchone()[0]
def sha(b):return hashlib.sha256(b).hexdigest()
def normal_path(value):
    value=str(value);prefix=chr(92)*2+"?"+chr(92)
    return (value[len(prefix):] if value.startswith(prefix) else value).casefold()
def set_(k,v):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v))
def has(t):return one("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?",(t,))>0
def records(t):
    return [json.loads(r[0]) for r in db.execute(f"SELECT record FROM {t} ORDER BY rowid")] if has(t) else []
def configs():return records("canvas_workflow_trigger_configs")
def launches():return records("canvas_workflow_launch_intents")
def batches():return records("canvas_workflow_trigger_batches")
def runs():return records("canvas_workflow_live_runs")
def pending():return [r for r in launches() if r["phase"]=="Pending"]
def logs():
    p=pathlib.Path("workflow-model.jsonl");return [json.loads(l) for l in p.read_text(encoding="utf-8").splitlines()] if p.exists() else []
def notes():return one("SELECT count(*) FROM notes WHERE title='QA exact triggered note'")
def snapshot():
    ts=["canvas_workflow_trigger_configs","canvas_workflow_trigger_batches","canvas_workflow_launch_intents","canvas_workflow_trigger_holds"]
    return {t:[list(r) for r in db.execute(f"SELECT * FROM {t} ORDER BY rowid")] if has(t) else [] for t in ts}
def legacy_job():
    return {"id":91,"bot":91,"enabled":False,"request":"Legacy disabled QA routine","project":None,"task":None,"reference":None,"last":None,"web_postponed":False,"english":True,"priority":None,"role":False,"original":"Legacy disabled QA routine","project_name":"","task_name":"","trigger":{"Regular":[127,480]},"output":"Priorities","filter":"","draft":False,"start":"2026-12-01","zone":None,"legacy":False,"period":None,"resumed":None,"name":"Legacy disabled QA routine"}
def unchanged():
    assert one("SELECT body FROM notes WHERE title='Original synthetic private note'")=="PRIVATE_WORKSPACE_443"
    assert one("SELECT text FROM canvas_items WHERE id=91")=="ORIGINAL_DIAGRAM_443"
    assert one("SELECT count(*) FROM tasks")==0 and one("SELECT count(*) FROM notes")==1+notes()
    assert (root/"Files"/"private-qa443.txt").read_bytes()==b"PRIVATE_ATTACHMENT_443\n"
    assert one("SELECT count(*) FROM file_assets WHERE relative_path='Files/private-qa443.txt' AND availability='available'")==1
    history=one("SELECT value FROM settings WHERE key='native.chats.bot.91'")
    assert "PRIVATE_HISTORY_443" in history and "Old answer" in history and "private-qa443.txt" in history
    assert "QA exact workflow output" not in history
    old=list(db.execute("SELECT id,bot,config,enabled,identity FROM bot_jobs ORDER BY id"))
    assert len(old)==1 and list(old[0])[:2]==[91,91] and old[0]["enabled"]==0 and old[0]["identity"]=="legacy-disabled-443"
    assert json.loads(old[0]["config"])==legacy_job()
    assert not one("SELECT count(*) FROM settings WHERE key='native.make.v1'")
    assert not one("SELECT count(*) FROM bot_runs")
    assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
    if notes():assert one("SELECT body FROM notes WHERE title='QA exact triggered note'")=="QA exact workflow output 1"
    for lr in logs():
        assert lr["path"]=="/v1/chat/completions",lr["path"]
        assert "PRIVATE_" not in json.dumps(lr),"private input or file marker reached actual provider"
        q=lr["request"]
        assert q["model"]=="workflow-fake" and q["max_tokens"]==2048 and len(q["messages"])==2
        assert "APPROVED_TRIGGER_443_MARKER" in q["messages"][0]["content"]
        assert q["messages"][1]=={"role":"user","content":"QA CURRENT LAUNCH 443"}
def no_model(n=0):
    assert len(logs())==n,(len(logs()),n)
    assert len(runs())==n,(len(runs()),n)
def exactly_pending(files):
    p=pending();assert len(p)==1,(p,launches());r=p[0]
    assert sorted(r["files"])==sorted(files),(r["files"],files)
    assert r["run"] is None and len(r["digest"])==64 and len(r["source_key"])==64
    return r
if phase=="seed":
    assert not has("canvas_workflow_trigger_configs")
    for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Synthetic trigger QA","provider.model":"workflow-fake","provider.url":"http://127.0.0.1:11434","bot.learns":"off","backup.auto_enabled":"false"}.items():set_(k,v)
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(91,'QA Trigger Bot','PRIVATE_PROFILE_443')")
    set_("native.chats.bot.91",json.dumps({"folders":[],"chats":[{"id":1,"title":"Old synthetic chat","attachments":[{"name":"private-qa443.txt","path":"Files/private-qa443.txt"}],"turns":[[True,"PRIVATE_HISTORY_443"],[False,"Old answer"]]}],"archived":[],"current":1}))
    db.execute("INSERT INTO bot_jobs(id,bot,config,identity,enabled) VALUES(91,91,?,'legacy-disabled-443',0)",(json.dumps(legacy_job()),))
    body={"name":"QA format 443","purpose":"Format current explicit text","triggers":[],"steps":["Include APPROVED_TRIGGER_443_MARKER"],"limits":["Use only supplied synthetic text"],"stops":[]}
    raw='---\nname: "QA format 443"\ndescription: "Format current explicit text"\nversion: 1\npermissions: []\n---\n\n## Steps\n- Include APPROVED_TRIGGER_443_MARKER\n\n## Limits\n- Use only supplied synthetic text\n'
    h=sha(raw.encode());sid=91
    db.execute("INSERT INTO bot_skills(id,bot,project,active,paused,next) VALUES(?,91,NULL,1,0,2)",(sid,))
    db.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,1,?,?,1,NULL,1)",(sid,json.dumps(body),json.dumps({"chat":None,"turn":None,"manual":True})))
    db.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?,1,?,?)",(sid,raw,h))
    db.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?,91,?)",(sid,h))
    db.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?,1,NULL,'publish',1)",(sid,))
    p=root/"bots"/"91"/"skills"/"vestra-managed-91"/"SKILL.md";p.parent.mkdir(parents=True,exist_ok=False);p.write_bytes(raw.encode())
    db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES('Original synthetic private note','Inbox','','PRIVATE_WORKSPACE_443',1)")
    db.execute("INSERT INTO canvas_items(id,kind,x,y,w,h,text,color,updated_at,canvas_id) VALUES(91,'sticky',200,100,180,120,'ORIGINAL_DIAGRAM_443','amber',1,1)")
    (root/"Files"/"private-qa443.txt").write_bytes(b"PRIVATE_ATTACHMENT_443\n")
    db.execute("INSERT INTO file_assets(name,relative_path,mime_type,size_bytes,folder,availability,created_at,updated_at) VALUES(?,?,?,?,?,?,1,1)",("private-qa443.txt","Files/private-qa443.txt","text/plain",len(b"PRIVATE_ATTACHMENT_443\n"),"Files","available"))
    model={"provider":"custom","via":"custom","model":"workflow-fake","base":"http://127.0.0.1:11434"}
    source="Schedule" if case=="schedule" else "File";pattern="Daily local review" if source=="Schedule" else ".xlsx"
    definition={"nodes":[{"id":1,"label":source+" trigger","kind":{"type":"Trigger","source":source,"pattern":pattern}},{"id":2,"label":"Bot Step","kind":{"type":"BotStep","bot_id":91,"skill":f"managed:{sid}:1:{h}","cloud_model":"local|"+json.dumps(model,separators=(",",":")),"sample":"PRIVATE_SAMPLE_443","fail_sample":False}},{"id":3,"label":"Note","kind":{"type":"Action","output":"Note","title":"QA exact triggered note"}}],"edges":[{"from":1,"to":2,"route":"Next"},{"from":2,"to":3,"route":"Next"}],"hop_limit":8,"timeout_ms":30000}
    db.execute("CREATE TABLE IF NOT EXISTS canvas_workflows(canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE,revision INTEGER NOT NULL CHECK(revision>0),definition TEXT NOT NULL)")
    db.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(1,1,?)",(json.dumps(definition),))
    db.commit();print("Synthetic approved current graph and one legitimate pre-existing disabled legacy-compatible local routine seeded; no trigger authority yet.")
elif phase=="pre-enable":
    assert not any(c["enabled"] for c in configs());no_model()
elif phase.startswith("enabled"):
    cs=configs();assert len(cs)==1 and cs[0]["enabled"]
    c=cs[0];assert c["spec"]["canvas"]==1 and c["spec"]["revision"]==1 and c["spec"]["binding"]["bot"]==91
    assert normal_path(c["spec"]["root"])==normal_path(root.resolve()),(c["spec"]["root"],str(root.resolve()))
    if case=="schedule":
        assert c["spec"]["mode"].get("Daily",{}).get("minute")==int(extra)
    else:
        mode=c["spec"]["mode"]["File"];assert mode["extension"]==".xlsx" and mode["hourly"]==4
        assert normal_path(mode["folder"])==normal_path(watch.resolve())
    if phase=="enabled":assert not launches()
    no_model()
elif phase=="idle":
    assert not pending();no_model()
elif phase=="offer":
    p=exactly_pending([] if case=="schedule" else ["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"])
    assert (p["period"] is not None)==(case=="schedule")
    no_model();assert notes()==0
elif phase=="current-empty":
    exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model()
elif phase=="live-wait":
    assert not pending() and len(launches())==1
    launch=launches()[0];r=runs()[0];assert launch["phase"]=="Consumed" and launch["run"]==r["id"]
    assert r["phase"]=="Waiting" and r["receipt"] is None and notes()==0
    assert r["attempt"]["usage"]=={"input":13,"output":7,"total":20}
    assert r["pending"]["body"]=="QA exact workflow output 1"
    no_model(1)
elif phase=="accepted":
    assert len(runs())==1 and len(launches())==1;no_model(1)
    r=runs()[0];assert r["phase"]=="Done" and r["receipt"]["output"]=="Note" and notes()==1
    assert launches()[0]["run"]==r["id"]
elif phase=="paused":
    assert len(configs())==1 and not configs()[0]["enabled"]
    assert not pending() and len(launches())==1 and notes()==1;no_model(1)
elif phase=="schedule-dismiss":
    assert len(launches())==1 and launches()[0]["phase"]=="Rejected" and runs()==[];no_model()
elif phase=="restored-held":
    assert len(configs())==1 and not configs()[0]["enabled"]
    assert len(launches())==1 and launches()[0]["phase"]=="Held" and not pending() and not batches()
    assert one("SELECT count(*) FROM canvas_workflow_trigger_holds")>=2;no_model()
elif phase=="restored-fresh":
    assert configs()[0]["enabled"] and configs()[0]["epoch"]>=2
    assert len(launches())==2 and launches()[0]["phase"]=="Held"
    exactly_pending(["RESTORED_FRESH_443.xlsx"]);no_model()
elif phase=="source-snapshot":
    exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"])
    pathlib.Path("source-trigger-oracle.json").write_text(json.dumps(snapshot(),sort_keys=True),encoding="utf-8")
    no_model()
elif phase in ("source-unchanged","old-no-run"):
    before=json.loads(pathlib.Path("source-trigger-oracle.json").read_text(encoding="utf-8"))
    assert snapshot()==before,"old or restored workspace modified source trigger authority"
    exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model()
elif phase=="upgrade-held":
    assert configs()[0]["enabled"] and len(launches())==1 and launches()[0]["phase"]=="Held"
    assert not pending() and not batches();no_model()
elif phase=="upgrade-new":
    assert len(launches())==2 and launches()[0]["phase"]=="Held"
    exactly_pending(["UPGRADE_NEW_443.xlsx"]);no_model()
else:raise AssertionError(phase)
if phase!="seed":unchanged();print("PASS exact installed trigger",phase,"calls",len(logs()),"launches",len(launches()),"notes",notes())
