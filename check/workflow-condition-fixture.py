"""Installed app only: create exact canonical *synthetic* input fixture and audit actual output."""
import sqlite3, pathlib, json, sys, hashlib, time, zipfile, os, xml.etree.ElementTree as ET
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
yes=output=="Yes"
branch_node=5 if yes else 7
action="Note" if yes else "Notch"
title="QA yes note" if yes else "QA no notice"
answer="MATCH branch" if yes else "other branch"
def unchanged():
    assert one("SELECT body FROM notes WHERE title='Existing private synthetic note'")=="PRIVATE_WORKSPACE_364_MARKER"
    assert one("SELECT text FROM canvas_items WHERE id=91")=="Existing diagram unchanged"
    assert one("SELECT count(*) FROM tasks")==0
    assert (root/"Files"/"private-qa.txt").read_bytes()==b"PRIVATE_ATTACHMENT_364_MARKER\n"
    assert "PRIVATE_HISTORY_364_MARKER" in one("SELECT value FROM settings WHERE key='native.chats.bot.91'")
    assert not list((root/"Exports").iterdir())
    vals=list(db.execute("SELECT value FROM settings WHERE key='native.make.v1'"))
    assert not vals or json.loads(vals[0][0])==[]
    for row in db.execute("SELECT value FROM settings WHERE key LIKE 'native.chats%'"):
        assert answer not in row[0]
    for entry in logs():
        raw=json.dumps(entry)
        assert "PRIVATE_" not in raw and "SAMPLE_FALLBACK_364" not in raw
        assert entry["path"]=="/v1/chat/completions"
        req=entry["request"]
        assert req["model"]=="workflow-fake" and len(req["messages"])==2 and req["max_tokens"]==2048
        assert req["messages"][0]["role"]=="system" and "APPROVED_SKILL_364_MARKER" in req["messages"][0]["content"]
        assert req["messages"][1]=={"role":"user","content":"QA CURRENT INPUT 364"}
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
    definition={"nodes":[{"id":1,"label":"Manual typed input","kind":{"type":"Trigger","source":"Schedule","pattern":"Manual only; no scheduler"}},{"id":2,"label":"Bot Step","kind":{"type":"BotStep","bot_id":91,"skill":f"managed:{sid}:1:{h}","cloud_model":"local|"+json.dumps(model,separators=(",",":")),"sample":"SAMPLE_FALLBACK_364","fail_sample":False}},{"id":3,"label":"Condition","kind":{"type":"Condition","contains":"MATCH"}},{"id":4,"label":"Yes transform","kind":{"type":"Transform","operation":"Trim","value":""}},{"id":5,"label":"Yes Note","kind":{"type":"Action","output":"Note","title":"QA yes note"}},{"id":6,"label":"No transform","kind":{"type":"Transform","operation":"Trim","value":""}},{"id":7,"label":"No Notch","kind":{"type":"Action","output":"Notch","title":"QA no notice"}}],"edges":[{"from":1,"to":2,"route":"Next"},{"from":2,"to":3,"route":"Next"},{"from":3,"to":4,"route":"Yes"},{"from":4,"to":5,"route":"Next"},{"from":3,"to":6,"route":"No"},{"from":6,"to":7,"route":"Next"}],"hop_limit":8,"timeout_ms":30000}
    db.execute("CREATE TABLE IF NOT EXISTS canvas_workflows(canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE,revision INTEGER NOT NULL CHECK(revision>0),definition TEXT NOT NULL)")
    db.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(1,1,?)",(json.dumps(definition),))
    db.commit();print("Seeded approved synthetic skill, saved workflow, private markers; no runs/actions pre-created.")
elif phase=="selected":
    row=db.execute("SELECT revision,definition FROM canvas_workflows WHERE canvas_id=1").fetchone();assert row["revision"]==2
    node=json.loads(row["definition"])["nodes"][1]["kind"]
    skill=(root/"bots"/"91"/"skills"/"vestra-managed-91"/"SKILL.md").read_bytes()
    assert node["bot_id"]==91 and node["skill"]=="managed:91:1:"+sha(skill)
    assert json.loads(node["cloud_model"].removeprefix("local|"))=={"provider":"custom","via":"custom","model":"workflow-fake","base":"http://127.0.0.1:11434"}
    assert not records() and not logs() and one("SELECT count(*) FROM notes")==1
elif phase=="cancel":
    assert not records() and not logs() and one("SELECT count(*) FROM notes")==1
elif phase=="wait":
    rs=records();assert len(rs)==1 and len(logs())==1
    r=rs[0];assert r["phase"]=="Waiting",(r["phase"],r["words"])
    p=r["pending"];assert (p["node"],p["output"],p["title"],p["body"])==(branch_node,action,title,answer)
    assert len(p["digest"])==64 and p.get("file") is None
    assert r["receipt"] is None and r["notice"] is None and r.get("publication") is None
    assert r["attempt"]["usage"]=={"input":13,"output":7,"total":20}
    assert one("SELECT count(*) FROM notes")==1
elif phase in ("accepted","restart"):
    rs=records();assert len(rs)==1 and len(logs())==1
    r=rs[0];assert r["phase"]=="Done",(r["phase"],r["words"])
    receipt=r["receipt"];assert (receipt["node"],receipt["output"])==(branch_node,action)
    assert len(receipt["digest"])==64 and r["pending"] is None and r.get("publication") is None
    assert receipt.get("file") is None
    if yes:
        assert r["notice"] is None and one("SELECT count(*) FROM notes")==2
        note=db.execute("SELECT title,body FROM notes WHERE id=?",(receipt["id"],)).fetchone()
        assert tuple(note)==(title,answer)
    else:
        assert one("SELECT count(*) FROM notes")==1
        assert (r["notice"]["node"],r["notice"]["title"],r["notice"]["body"],r["notice"]["digest"])==(branch_node,title,answer,receipt["digest"])
    graph=json.loads(one("SELECT definition FROM canvas_workflows WHERE canvas_id=1"))
    evidence={"run":r,"graph":graph}
    path=pathlib.Path("workflow-receipts.json")
    if phase=="accepted":path.write_text(json.dumps(evidence,indent=2),encoding="utf-8")
    else:assert json.loads(path.read_text(encoding="utf-8"))==evidence
else:raise AssertionError(phase)
if phase!="seed":unchanged();print("PASS exact installed condition",output,phase,"calls",len(logs()),"notes",one("SELECT count(*) FROM notes"))
