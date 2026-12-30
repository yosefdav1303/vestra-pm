"""Installed app only: create exact canonical *synthetic* input fixture and audit actual output."""
import sqlite3, pathlib, json, sys, hashlib, time
root=pathlib.Path(sys.argv[1]);phase=sys.argv[2];output=sys.argv[3] if len(sys.argv)>3 else "Note"
dbp=root/".vestra"/"workspace.db"
db=sqlite3.connect(dbp,timeout=3);db.row_factory=sqlite3.Row
def one(sql,args=()):return db.execute(sql,args).fetchone()[0]
def sha(b):return hashlib.sha256(b).hexdigest()
def set_(key,val):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(key,val,1))
def logs():
    p=pathlib.Path("workflow-model.jsonl");return [json.loads(l) for l in p.read_text(encoding="utf-8").splitlines()] if p.exists() else []
def records():
    if not one("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='canvas_workflow_live_runs'"):return []
    rows=list(db.execute("SELECT id,canvas,root,session,phase,record FROM canvas_workflow_live_runs ORDER BY id"))
    out=[]
    for row in rows:
        r=json.loads(row["record"]);assert r["id"]==row["id"] and r["canvas"]==row["canvas"] and r["root"]==row["root"] and r["session"]==row["session"] and r["phase"].lower()==row["phase"]
        out.append(r)
    return out
def unchanged():
    assert one("SELECT body FROM notes WHERE title='Existing private synthetic note'")=="PRIVATE_WORKSPACE_364_MARKER"
    assert one("SELECT text FROM canvas_items WHERE id=91")=="Existing diagram unchanged"
    assert one("SELECT count(*) FROM tasks")==0
    assert (root/"Files"/"private-qa.txt").read_bytes()==b"PRIVATE_ATTACHMENT_364_MARKER\n"
    history=one("SELECT value FROM settings WHERE key='native.chats.bot.91'")
    assert "PRIVATE_HISTORY_364_MARKER" in history and "Old answer" in history and "private-qa.txt" in history
    for row in db.execute("SELECT value FROM settings WHERE key LIKE 'native.chats%'"):
        # No history authored by this non-chat workflow.
        assert "QA exact workflow output" not in row[0]
    assert not one("SELECT count(*) FROM settings WHERE key='native.make.v1'"),"No fake Make index"
    assert not list((root/"Exports").glob("*"))
    assert one("SELECT count(*) FROM notes")==1+count_notes()
    if count_notes():assert one("SELECT body FROM notes WHERE title='QA exact approved local output'")=="QA exact workflow output 1"
    for entry in logs():
        raw=json.dumps(entry)
        assert "PRIVATE_" not in raw and "SAMPLE_FALLBACK_364" not in raw
        assert entry["path"]=="/v1/chat/completions",entry["path"]
        req=entry["request"]
        assert req["model"]=="workflow-fake" and len(req["messages"])==2 and req["max_tokens"]==2048
        assert req["messages"][0]["role"]=="system" and "APPROVED_SKILL_364_MARKER" in req["messages"][0]["content"]
        assert req["messages"][1]=={"role":"user","content":"QA CURRENT INPUT 364"}
def count_notes():return one("SELECT count(*) FROM notes WHERE title='QA exact approved local output'")
def status(index,expected,expected_calls,expected_notes):
    rs=records();assert len(rs)==index,(len(rs),index)
    r=rs[-1];assert r["phase"]==expected,(r["phase"],expected,r["words"])
    assert len(logs())==expected_calls,(len(logs()),expected_calls)
    assert count_notes()==expected_notes,(count_notes(),expected_notes)
    return r
if phase=="seed":
    assert not one("SELECT COUNT(*) FROM settings WHERE key='workflow.live.synthetic.fixture'")
    for k,v in {"workflow.live.synthetic.fixture":"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Synthetic workflow QA","provider.model":"workflow-fake","provider.url":"http://127.0.0.1:11434","bot.learns":"off","backup.auto_enabled":"false"}.items():set_(k,v)
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(91,'QA Workflow Bot','PRIVATE_PROFILE_364_MARKER')")
    set_("native.chats.bot.91",json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic old chat","attachments":[{"name":"private-qa.txt","path":"Files/private-qa.txt"}],"turns":[[True,"PRIVATE_HISTORY_364_MARKER"],[False,"Old answer"]]}],"archived":[],"current":1}))
    b={"name":"QA format","purpose":"Format explicit typed text","triggers":[],"steps":["Include APPROVED_SKILL_364_MARKER"],"limits":["Use only supplied synthetic text"],"stops":[]}
    raw='---\nname: "QA format"\ndescription: "Format explicit typed text"\nversion: 1\npermissions: []\n---\n\n## Steps\n- Include APPROVED_SKILL_364_MARKER\n\n## Limits\n- Use only supplied synthetic text\n'
    h=sha(raw.encode());sid=91
    db.execute("INSERT INTO bot_skills(id,bot,project,active,paused,next) VALUES(?,91,NULL,1,0,2)",(sid,))
    db.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,1,?,?,1,NULL,1)",(sid,json.dumps(b),json.dumps({"chat":None,"turn":None,"manual":True})))
    db.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?,1,?,?)",(sid,raw,h))
    db.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?,91,?)",(sid,h))
    db.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?,1,NULL,'publish',1)",(sid,))
    p=root/"bots"/"91"/"skills"/"vestra-managed-91"/"SKILL.md";p.parent.mkdir(parents=True,exist_ok=False);p.write_bytes(raw.encode())
    db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES('Existing private synthetic note','Inbox','','PRIVATE_WORKSPACE_364_MARKER',1)")
    db.execute("INSERT INTO canvas_items(id,kind,x,y,w,h,text,color,updated_at,canvas_id) VALUES(91,'sticky',200,100,180,120,'Existing diagram unchanged','amber',1,1)")
    (root/"Files"/"private-qa.txt").write_bytes(b"PRIVATE_ATTACHMENT_364_MARKER\n")
    model={"provider":"custom","via":"custom","model":"workflow-fake","base":"http://127.0.0.1:11434"}
    definition={"nodes":[{"id":1,"label":"Manual typed input","kind":{"type":"Trigger","source":"Schedule","pattern":"Manual only; no scheduler"}},{"id":2,"label":"Bot Step","kind":{"type":"BotStep","bot_id":91,"skill":f"managed:{sid}:1:{h}","cloud_model":"local|"+json.dumps(model,separators=(",",":")),"sample":"SAMPLE_FALLBACK_364","fail_sample":False}},{"id":3,"label":"Local output","kind":{"type":"Action","output":output,"title":"QA exact approved local output"}}],"edges":[{"from":1,"to":2,"route":"Next"},{"from":2,"to":3,"route":"Next"}],"hop_limit":8,"timeout_ms":30000}
    db.execute("CREATE TABLE IF NOT EXISTS canvas_workflows(canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE,revision INTEGER NOT NULL CHECK(revision>0),definition TEXT NOT NULL)")
    db.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(1,1,?)",(json.dumps(definition),))
    db.commit();print("Seeded approved synthetic skill, saved workflow, private markers; no runs/actions pre-created.")
elif phase=="selected":
    row=db.execute("SELECT revision,definition FROM canvas_workflows WHERE canvas_id=1").fetchone();assert row["revision"]==2
    node=json.loads(row["definition"])["nodes"][1]["kind"]
    skill=(root/"bots"/"91"/"skills"/"vestra-managed-91"/"SKILL.md").read_bytes()
    assert node["bot_id"]==91 and node["skill"]=="managed:91:1:"+sha(skill)
    assert json.loads(node["cloud_model"].removeprefix("local|"))=={"provider":"custom","via":"custom","model":"workflow-fake","base":"http://127.0.0.1:11434"}
    assert not records() and not logs() and count_notes()==0
elif phase=="cancel":
    assert not records() and not logs() and count_notes()==0
elif phase.startswith("wait:"):
    i=int(phase.split(":")[1]);r=status(i,"Waiting",i,1 if i>1 and output=="Note" else 0);assert r["receipt"] is None
    assert r["attempt"]["usage"]=={"input":13,"output":7,"total":20}
    assert r["pending"]["body"]==f"QA exact workflow output {i}" and r["pending"]["output"]==output and len(r["pending"]["digest"])==64
    assert r["notice"] is None
elif phase=="accepted":
    r=status(1,"Done",1,1 if output=="Note" else 0);assert r["pending"] is None and r["receipt"]["output"]==output
    assert len(r["receipt"]["digest"])==64 and len(r["attempt"]["request_digest"])==64
    if output=="Note":assert one("SELECT body FROM notes WHERE id=?",(r["receipt"]["id"],))=="QA exact workflow output 1"
    else:assert r["notice"]["body"]=="QA exact workflow output 1" and r["receipt"]["id"]==r["id"]
elif phase=="notice_closed":
    r=status(1,"Done",1,0);assert r["notice"] is None and r["receipt"]["output"]=="Notch"
elif phase=="rejected":
    r=status(2,"Rejected",2,1);assert r["pending"] is None and r["receipt"] is None
elif phase=="inflight":
    r=status(3,"Running",3,1);assert r["attempt"]["outcome"]=="Claimed" and r["attempt"]["usage"]["total"] is None
elif phase=="stopped":
    r=status(3,"Stopped",3,1);assert r["receipt"] is None and r["pending"] is None
elif phase=="restart":
    r=status(4,"Interrupted",4,1);assert r["pending"] is None and r["receipt"] is None
    assert [r["phase"] for r in records()]==["Done","Rejected","Stopped","Interrupted"]
else:raise AssertionError(phase)
if phase!="seed":unchanged();print("PASS exact installed",phase,"calls",len(logs()),"notes",count_notes())
