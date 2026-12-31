"""Actual installed scheduler/trigger UAT oracle. Only synthetic private markers."""
import sqlite3,pathlib,json,sys,hashlib,time,zipfile,xml.etree.ElementTree as ET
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
def notes():return one("SELECT count(*) FROM notes WHERE title='QA exact triggered Word'")
def snapshot():
    ts=["canvas_workflow_trigger_configs","canvas_workflow_trigger_batches","canvas_workflow_launch_intents","canvas_workflow_trigger_holds"]
    return {t:[list(r) for r in db.execute(f"SELECT * FROM {t} ORDER BY rowid")] if has(t) else [] for t in ts}
def legacy_job():
    return {"id":91,"bot":91,"enabled":False,"request":"Legacy disabled QA routine","project":None,"task":None,"reference":None,"last":None,"web_postponed":False,"english":True,"priority":None,"role":False,"original":"Legacy disabled QA routine","project_name":"","task_name":"","trigger":{"Regular":[127,480]},"output":"Priorities","filter":"","draft":False,"start":"2026-12-01","zone":None,"legacy":False,"period":None,"resumed":None,"name":"Legacy disabled QA routine"}
def owner_state():
    nid=int(pathlib.Path("arbitration-owner-id.txt").read_text())
    body=one("SELECT body FROM notes WHERE id=?",(nid,))
    hist=[r[0] for r in db.execute("SELECT body FROM note_versions WHERE note_id=? ORDER BY id",(nid,))]
    receipts=[list(r) for r in db.execute("SELECT note,length(action),length(session),length(before_digest),length(after_digest) FROM whatsapp_owner_note_receipts")] if has("whatsapp_owner_note_receipts") else []
    out=root/".vestra"/"synthetic-owner-outbound.jsonl"
    outbound=[json.loads(l) for l in out.read_text(encoding="utf-8").splitlines()] if out.exists() else []
    return nid,body,hist,receipts,outbound
def owner_before(require_ack=False):
    nid,body,hist,receipts,out=owner_state()
    assert body=="Original owner review body" and hist==["Prior owner history"] and receipts==[]
    if require_ack:assert len(out)==1 and out[0]["jid"]=="62000000001@s.whatsapp.net" and out[0]["text"]=="Menunggu Accept di desktop Windows"
def owner_after():
    nid,body,hist,receipts,out=owner_state()
    assert body=="Replacement owner review body" and hist==["Prior owner history","Original owner review body"] and len(receipts)==1 and receipts[0][0]==nid
    assert all(v==64 for v in receipts[0][1:])
    assert len(out)==1 and out[0]["jid"]=="62000000001@s.whatsapp.net" and out[0]["text"]=="Menunggu Accept di desktop Windows"
    pathlib.Path("owner-arbitration-state.json").write_text(json.dumps({"body":body,"history":hist,"receipts":receipts,"outbound":out},indent=2),encoding="utf-8")
def group_unchanged():
    original=json.loads(pathlib.Path("arbitration-group-original.json").read_text(encoding="utf-8"))
    actual=json.loads(one("SELECT value FROM settings WHERE key='native.bot.group.v1'"))
    assert actual==original,"Group fixture must not be mutated or replayed"
def reminder_absent():
    raw=one("SELECT value FROM settings WHERE key='notch.reminders'")
    assert not any(x.get("id")==9801 and not x.get("closed") for x in json.loads(raw))
def unchanged():
    group_unchanged()
    assert one("SELECT body FROM notes WHERE title='Original synthetic private note'")=="PRIVATE_WORKSPACE_443"
    assert one("SELECT text FROM canvas_items WHERE id=91")=="ORIGINAL_DIAGRAM_443"
    assert one("SELECT count(*) FROM tasks")==0 and one("SELECT count(*) FROM notes")==2+notes()
    assert (root/"Files"/"private-qa443.txt").read_bytes()==b"PRIVATE_ATTACHMENT_443\n"
    assert one("SELECT count(*) FROM file_assets WHERE relative_path='Files/private-qa443.txt' AND availability='available'")==1
    history=one("SELECT value FROM settings WHERE key='native.chats.bot.91'")
    assert "PRIVATE_HISTORY_443" in history and "Old answer" in history and "private-qa443.txt" in history
    assert "QA exact workflow output" not in history
    old=list(db.execute("SELECT id,bot,config,enabled,identity FROM bot_jobs ORDER BY id"))
    assert len(old)==1 and list(old[0])[:2]==[91,91] and old[0]["enabled"]==0 and old[0]["identity"]=="legacy-disabled-443"
    assert json.loads(old[0]["config"])==legacy_job()
    rs=runs();done=[r for r in rs if r["phase"]=="Done"]
    vals=list(db.execute("SELECT value FROM settings WHERE key='native.make.v1'"))
    made=json.loads(vals[0][0]) if vals else []
    assert len(made)==len(done)
    outputs=list((root/"Exports").iterdir());assert len(outputs)==len(done)
    for r in done:
        rec=r["receipt"];file=rec["file"];spec=file["spec"];path=root/"Exports"/spec["name"]
        assert rec["output"]=="Word" and file["spec"]["output"]=="Word"
        data=path.read_bytes();assert sha(data)==file["output_sha256"]==spec["expected_sha256"]
        assert spec["source_sha256"]==sha(b"QA exact workflow output 1")
        with zipfile.ZipFile(path) as z:
            assert z.testzip() is None
            xml=ET.fromstring(z.read("word/document.xml"))
            words=" ".join(x.text or "" for x in xml.iter("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}t"))
            assert "QA exact triggered Word" in words and "QA exact workflow output 1" in words
        row=made[0];src=row["origin"]["Workflow"]
        assert row["id"]==rec["id"] and row["chat"] is None and row["turn"] is None
        assert src["run"]==r["id"] and src["canvas"]==r["canvas"] and src["node"]==rec["node"]
        assert row["review_sha256"]==rec["digest"] and row["output_sha256"]==sha(data)
        assert row["source_sha256"]==spec["source_sha256"] and row["bot"]==91
        out=pathlib.Path("approved-output");out.mkdir(exist_ok=True)
        (out/path.name).write_bytes(data)
        pathlib.Path("trigger-export-receipts.json").write_text(json.dumps({"launches":launches(),"runs":rs,"make":made},indent=2),encoding="utf-8")
    assert not one("SELECT count(*) FROM bot_runs")
    assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
    assert notes()==0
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
    definition={"nodes":[{"id":1,"label":source+" trigger","kind":{"type":"Trigger","source":source,"pattern":pattern}},{"id":2,"label":"Bot Step","kind":{"type":"BotStep","bot_id":91,"skill":f"managed:{sid}:1:{h}","cloud_model":"local|"+json.dumps(model,separators=(",",":")),"sample":"PRIVATE_SAMPLE_443","fail_sample":False}},{"id":3,"label":"Word","kind":{"type":"Action","output":"Word","title":"QA exact triggered Word"}}],"edges":[{"from":1,"to":2,"route":"Next"},{"from":2,"to":3,"route":"Next"}],"hop_limit":8,"timeout_ms":30000}
    db.execute("CREATE TABLE IF NOT EXISTS canvas_workflows(canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE,revision INTEGER NOT NULL CHECK(revision>0),definition TEXT NOT NULL)")
    db.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(1,1,?)",(json.dumps(definition),))
    owner=db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES('Synthetic exact owner title','','','Original owner review body',1)").lastrowid
    db.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES(?,'Prior title','','','Prior owner history',1)",(owner,))
    m0={"id":0,"name":"Vestra","color":None};m91={"id":91,"name":"QA Trigger Bot","color":None}
    prop={"job":1,"to":m91,"task":"Synthetic held group handoff; no action authorized","stamp":"1"*64,"model":"workflow-fake","capped":False}
    job={"id":1,"to":m0,"from":None,"parent":None,"task":"Synthetic historical group prompt","chain":[0],"stamp":"2"*64,"model":"workflow-fake","status":"Done","answer":"Synthetic group history","answer_raw":"Synthetic group history","error":None,"tokens":None,"proposed":prop,"decision":"Pending"}
    room={"schema":1,"members":[m0,m91],"leader":0,"next":2,"jobs":[job],"proposal":prop,"paused":False}
    raw=json.dumps(room,separators=(",",":"));set_("native.bot.group.v1",raw)
    set_("native.morning-brief.config",json.dumps(dict(enabled=False,minute=0,catchup_end=1439,quiet_start=0,quiet_end=0,weekdays=False)))
    set_("notch.hidden","false")
    db.commit()
    pathlib.Path("arbitration-owner-id.txt").write_text(str(owner),encoding="ascii")
    pathlib.Path("arbitration-group-original.json").write_text(raw,encoding="utf-8")
    (root/".vestra"/"synthetic-owner-uat.ok").touch()
    print("Synthetic workspace seeded: exact graph, disabled routine, owner Note and read-only held group handoff; no launch or note action authority.")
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
elif phase=="both-pending":
    exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model();owner_before(True)
elif phase=="reminder-set":
    exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model();owner_before(True)
    set_("notch.reminders",json.dumps([{"id":9801,"text":"Synthetic arbitration reminder","at":int(time.time())-1,"rings":True,"once":True}]))
    db.commit()
elif phase=="reminder-dismissed":
    reminder_absent();exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model();owner_before(True)
elif phase=="wa-accepted":
    reminder_absent();exactly_pending(["PRIVATE_FILENAME_A_443.xlsx","PRIVATE_FILENAME_B_443.xlsx"]);no_model();owner_after()
elif phase=="arbitration-final":
    reminder_absent();owner_after();assert len(runs())==1 and runs()[0]["phase"]=="Done";assert len(launches())==1 and launches()[0]["phase"]=="Consumed";no_model(1)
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
    r=runs()[0];assert r["phase"]=="Done" and r["receipt"]["output"]=="Word" and notes()==0
    assert launches()[0]["run"]==r["id"]
elif phase=="paused":
    assert len(configs())==1 and not configs()[0]["enabled"]
    assert not pending() and len(launches())==1 and notes()==0;no_model(1)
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
