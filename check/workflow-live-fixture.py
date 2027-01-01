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
def result(i):
    return json.dumps({"headers":["Item","Qty"],"rows":[[f"QA exact workflow output {i}",12],["adjustment",-3]]},separators=(",",":")) if output=="Excel" else f"QA exact workflow output {i}"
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
    rows=records()
    done=[r for r in rows if r["phase"]=="Done"]
    vals=list(db.execute("SELECT value FROM settings WHERE key='native.make.v1'"))
    made=json.loads(vals[0][0]) if vals else []
    assert len(made)==len(done),(made,done)
    paths=[]
    for d in done:
        rec=d["receipt"]; file=rec["file"]; spec=file["spec"]
        path=root/"Exports"/spec["name"]; data=path.read_bytes(); paths.append(path.name)
        assert path.is_file() and sha(data)==file["output_sha256"]==spec["expected_sha256"]
        assert rec["output"]==output and file["input_sha256"]==d["input_digest"] and file["request_sha256"]==d["attempt"]["request_digest"]
        assert file["title"]=="QA exact approved local output"
        expected=result(1)
        assert spec["source_sha256"]==sha(expected.encode())
        if output=="Word":
            with zipfile.ZipFile(path) as z:
                assert z.testzip() is None
                xml=ET.fromstring(z.read("word/document.xml"))
                words=" ".join(x.text or "" for x in xml.iter("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}t"))
                assert "QA exact approved local output" in words and expected in words,words
        elif output=="Pptx":
            with zipfile.ZipFile(path) as z:
                assert z.testzip() is None
                names=z.namelist()
                assert "ppt/presentation.xml" in names and "[Content_Types].xml" in names
                ET.fromstring(z.read("ppt/presentation.xml"))
                ET.fromstring(z.read("[Content_Types].xml"))
                assert not any(n.startswith(("ppt/charts/","ppt/embeddings/","ppt/media/")) for n in names)
                slides=[n for n in names if n.startswith("ppt/slides/slide") and n.endswith(".xml")]
                assert slides
                words=" ".join(x.text or "" for n in slides for x in ET.fromstring(z.read(n)).iter("{http://schemas.openxmlformats.org/drawingml/2006/main}t"))
                assert "QA exact approved local output" in words and expected in words and "Model-provided figures are not independently verified" in words,words
                for name in names:
                    if name.endswith(".rels"):
                        assert not any(x.get("TargetMode")=="External" for x in ET.fromstring(z.read(name)))
        elif output=="Excel":
            with zipfile.ZipFile(path) as z:
                assert z.testzip() is None
                assert set(z.namelist())=={"[Content_Types].xml","_rels/.rels","xl/workbook.xml","xl/_rels/workbook.xml.rels","xl/worksheets/sheet1.xml"}
                for name in z.namelist():
                    xml=ET.fromstring(z.read(name))
                    if name.endswith(".rels"):
                        assert not any(x.get("TargetMode")=="External" for x in xml)
                ns={"s":"http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
                sheet=ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
                assert not sheet.findall(".//s:f",ns)
                cells={c.get("r"):(c.get("t"),c.findtext("s:is/s:t",namespaces=ns) if c.get("t")=="inlineStr" else c.findtext("s:v",namespaces=ns)) for c in sheet.findall(".//s:c",ns)}
                assert cells=={"A1":("inlineStr","Item"),"B1":("inlineStr","Qty"),"A2":("inlineStr","QA exact workflow output 1"),"B2":("n","12"),"A3":("inlineStr","adjustment"),"B3":("n","-3")},cells
                assert ET.fromstring(z.read("xl/workbook.xml")).find("s:sheets/s:sheet",ns).get("name")=="Draft (unverified)"
        else:
            assert data.decode()=="# QA exact approved local output\n\n"+expected,(data,expected)
        item=next(m for m in made if m["id"]==rec["id"])
        assert item["format"]=={"Word":"docx","Markdown":"markdown","Pptx":"pptx","Excel":"xlsx"}[output],item
        assert item["chat"] is None and item["turn"] is None and item["bot"]==91
        src=item["origin"]["Workflow"]
        assert src["canvas"]==d["canvas"] and src["run"]==d["id"] and src["node"]==rec["node"]
        assert src["graph_sha256"]==d["graph_digest"] and src["input_sha256"]==d["input_digest"] and src["request_sha256"]==file["request_sha256"]
        assert item["source_sha256"]==spec["source_sha256"] and item["review_sha256"]==rec["digest"] and item["output_sha256"]==sha(data)
        assert item["removed_at"] is None and item["root"]==d["root"] and item["location"]["Managed"]==path.name
    assert sorted(p.name for p in (root/"Exports").iterdir())==sorted(paths)
    assert one("SELECT count(*) FROM notes")==1
    for entry in logs():
        raw=json.dumps(entry)
        assert "PRIVATE_" not in raw and "SAMPLE_FALLBACK_364" not in raw
        assert entry["path"]=="/v1/chat/completions",entry["path"]
        req=entry["request"]
        assert req["model"]=="workflow-fake" and len(req["messages"])==2 and req["max_tokens"]==2048
        assert req["messages"][0]["role"]=="system" and "APPROVED_SKILL_364_MARKER" in req["messages"][0]["content"]
        if output=="Excel":assert "exact Excel table contract" in req["messages"][0]["content"]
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
    i=int(phase.split(":")[1]);r=status(i,"Waiting",i,0);assert r["receipt"] is None
    assert r["attempt"]["usage"]=={"input":13,"output":7,"total":20}
    assert r["pending"]["body"]==result(i) and r["pending"]["output"]==output and len(r["pending"]["digest"])==64
    assert r["notice"] is None and r["pending"]["file"] and not (root/"Exports"/r["pending"]["file"]["name"]).exists()
elif phase=="invalid":
    r=status(1,"Stopped",1,0);assert r["receipt"] is None and r["pending"] is None and r.get("publication") is None
    assert "formula-like" in r["words"] and "=1+1" not in r["words"],r["words"]
    assert not list((root/"Exports").iterdir())
    print("ACTUAL_INVALID_EXCEL_FORMULA_REJECTED_NO_FILE_OR_RECEIPT")
elif phase=="accepted":
    r=status(1,"Done",1,0);assert r["pending"] is None and r["receipt"]["output"]==output
    assert len(r["receipt"]["digest"])==64 and len(r["attempt"]["request_digest"])==64
    assert r["notice"] is None and r["receipt"]["file"]
    print(json.dumps({"make_id":r["receipt"]["id"],"run_id":r["id"],"file":r["receipt"]["file"]}))
elif phase=="rejected":
    r=status(2,"Rejected",2,0);assert r["pending"] is None and r["receipt"] is None
elif phase=="occupy":
    r=status(3,"Waiting",3,0);assert r["pending"]["file"]
    unchanged()
    path=root/"Exports"/r["pending"]["file"]["name"]
    with path.open("xb") as f:f.write(b"synthetic occupied destination sentinel")
    print("Synthetic occupied exact target",path.name)
elif phase=="occupied":
    r=status(3,"Error",3,0)
    assert r["receipt"] is None and r["pending"] is None and r["publication"]
    path=root/"Exports"/r["publication"]["spec"]["name"]
    assert path.read_bytes()==b"synthetic occupied destination sentinel"
    assert "occupied" in r["words"].lower()
    path.unlink()
    print("Exact physical approval refused occupied file; original sentinel unchanged")
elif phase=="link-exports":
    r=status(4,"Waiting",4,0);assert r["pending"]["file"];unchanged()
    managed=root/"Exports"; held=root/"Exports.qa-held"; target=root/"qa-link-target"
    assert not held.exists() and not target.exists()
    target.mkdir();(target/"sentinel.txt").write_bytes(b"synthetic reparse target")
    managed.rename(held)
    try:
        os.symlink(target,managed,target_is_directory=True)
        assert managed.is_symlink() and managed.resolve()==target.resolve()
        print("Actual synthetic directory link in reviewed destination")
    except OSError as exc:
        assert not managed.exists() and not managed.is_symlink()
        held.rename(managed)
        pathlib.Path("link-unsupported.flag").write_text(str(exc),encoding="utf-8")
        print("Windows reparse fixture unsupported; will physically reject instead",exc)
elif phase=="linked-refused":
    r=status(4,"Error",4,0)
    assert r["receipt"] is None and r["pending"] is None and r["publication"]
    assert "linked" in r["words"].lower() or "unavailable" in r["words"].lower(),r["words"]
    managed=root/"Exports"; held=root/"Exports.qa-held"; target=root/"qa-link-target"
    assert managed.is_symlink() and managed.resolve()==target.resolve()
    assert list(target.iterdir())==[target/"sentinel.txt"] and (target/"sentinel.txt").read_bytes()==b"synthetic reparse target"
    if os.name=="nt":os.rmdir(managed)
    else:managed.unlink()
    assert not managed.exists() and not managed.is_symlink();held.rename(managed)
    print("Actual linked Exports rejected; target sentinel and original outputs preserved")
elif phase=="link-unsupported":
    assert pathlib.Path("link-unsupported.flag").exists()
    r=status(4,"Rejected",4,0);assert r["receipt"] is None and r["pending"] is None
    print("Actual reparse test NOT RUN: OS fixture unsupported")
elif phase=="inflight":
    r=status(5,"Running",5,0);assert r["attempt"]["outcome"]=="Claimed" and r["attempt"]["usage"]["total"] is None
elif phase=="stopped":
    r=status(5,"Stopped",5,0);assert r["receipt"] is None and r["pending"] is None
elif phase=="restart":
    r=status(6,"Interrupted",6,0);assert r["pending"] is None and r["receipt"] is None
    assert [r["phase"] for r in records()]==["Done","Rejected","Error","Rejected" if pathlib.Path("link-unsupported.flag").exists() else "Error","Stopped","Interrupted"]
elif phase=="tamper":
    unchanged()
    r=records()[0];spec=r["receipt"]["file"]["spec"];path=root/"Exports"/spec["name"]
    data=path.read_bytes();assert sha(data)==spec["expected_sha256"]
    with pathlib.Path("proof-original-output.bak").open("xb") as f:f.write(data)
    path.write_bytes(b"synthetic tampered local output")
    print("Tampered exact synthetic output only",path.name)
elif phase=="restore-tamper":
    r=records()[0];spec=r["receipt"]["file"]["spec"];path=root/"Exports"/spec["name"]
    assert path.read_bytes()==b"synthetic tampered local output"
    backup=pathlib.Path("proof-original-output.bak");data=backup.read_bytes();assert sha(data)==spec["expected_sha256"]
    path.write_bytes(data);backup.unlink()
elif phase=="evidence":
    assert [r["phase"] for r in records()]==["Done","Rejected","Error","Rejected" if pathlib.Path("link-unsupported.flag").exists() else "Error","Stopped","Interrupted"]
    unchanged()
    r=records()[0];name=r["receipt"]["file"]["spec"]["name"]
    evidence=pathlib.Path("approved-output");evidence.mkdir(exist_ok=True)
    (evidence/name).write_bytes((root/"Exports"/name).read_bytes())
    receipt={"runs":records(),"make":json.loads(one("SELECT value FROM settings WHERE key='native.make.v1'"))}
    pathlib.Path("workflow-receipts.json").write_text(json.dumps(receipt,indent=2),encoding="utf-8")
else:raise AssertionError(phase)
if phase not in ("seed","occupy","tamper","link-exports"):unchanged();print("PASS exact installed",phase,"calls",len(logs()),"notes",count_notes())
