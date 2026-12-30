"""Exact synthetic installed-group database and provider assertions."""
import pathlib,sqlite3,json,sys,time
phase=sys.argv[1];root=pathlib.Path(sys.argv[2]);dbp=root/".vestra"/"workspace.db";key="native.bot.group.v1"
def dbopen():return sqlite3.connect(dbp,timeout=15)
def put(db,k,v):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v))
def read(db,k):
    row=db.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone()
    return row[0] if row else None
def room(db):
    raw=read(db,key);return json.loads(raw) if raw else {}
def events():
    p=pathlib.Path("group-model.jsonl");return [json.loads(line) for line in p.read_text(encoding="utf-8").splitlines()] if p.is_file() else []
def calls():return [r for r in events() if r["event"]=="request"]
def exact_history(db):assert read(db,"native.chats")==pathlib.Path("group-baseline-chat.json").read_text(encoding="utf-8"),"ordinary private chat changed"
if phase=="init":
    for d in ["Notes","Projects","Files","Exports",".vestra"]:(root/d).mkdir(parents=True,exist_ok=True)
    assert not dbp.exists();sqlite3.connect(dbp).close()
elif phase=="seed":
    with dbopen() as db:
        assert read(db,key) is None
        for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Synthetic group","provider.model":"leader","provider.url":"http://127.0.0.1:11434","backup.auto_enabled":"false"}.items():put(db,k,v)
        put(db,"native.chats",json.dumps({"folders":[],"archived":[],"current":1,"chats":[{"id":1,"title":"Private synthetic ordinary","folder":"","turns":[[True,"PRIVATE_GROUP_ORDINARY_777"],[False,"PRIVATE_GROUP_ANSWER_777"]]}]}))
        db.execute("UPDATE bots SET instructions=?,color=? WHERE id=0",("LEADER_GROUP_ROLE","#ff9f5a"))
        for ident,name,role,model,color in [(21,"Budi","TWO_GROUP_ROLE","two","#3fc777"),(22,"Research","THREE_GROUP_ROLE","three","#7f9ab6"),(23,"Finance","FOUR_GROUP_ROLE","four","#a68aa5")]:
            selected=json.dumps({"provider":"custom","via":"custom","model":model,"base":"http://127.0.0.1:11434"})
            db.execute("INSERT INTO bots(id,name,instructions,model,color) VALUES(?,?,?,?,?)",(ident,name,role,selected,color))
        db.execute("INSERT INTO notes(title,body,updated_at) VALUES('Synthetic private','PRIVATE_GROUP_NOTE_777',1)")
        db.execute("INSERT INTO projects(id,name,description,status,color,created_at,updated_at) VALUES(101,'Synthetic project one','private scope one','active','#5b9dff',1,1),(102,'Synthetic project two','private scope two','active','#6bd7aa',1,1)")
        db.execute("UPDATE bots SET project=101 WHERE id IN (0,21)")
        db.execute("UPDATE bots SET project=102 WHERE id=22")
        db.execute("UPDATE bots SET builtins_off='workspace' WHERE id=23")
elif phase=="baseline":
    with dbopen() as db:
        raw=read(db,"native.chats");assert raw and "PRIVATE_GROUP_ANSWER_777" in raw
        pathlib.Path("group-baseline-chat.json").write_text(raw,encoding="utf-8")
elif phase=="wait":
    condition=sys.argv[3]
    with dbopen() as db:
        r=room(db);jobs=r.get("jobs",[])
        if condition=="created": ok=r.get("leader")==0 and [m["id"] for m in r.get("members",[])]==[0,21,22,23]
        elif condition.startswith("done:"):ok=len([j for j in jobs if j["status"]=="Done"])>=int(condition.split(":")[1])
        elif condition.startswith("call:"):ok=any(c["prompt"]==condition.split(":",1)[1] for c in calls())
        elif condition=="capped":ok=bool(r.get("proposal") and r["proposal"]["capped"])
        elif condition=="stopped":ok=bool(jobs and jobs[-1]["status"]=="Stopped")
        elif condition=="queued":ok=len(jobs)>=8 and jobs[-1]["status"]=="Queued"
        elif condition=="held":ok=len(jobs)>=8 and jobs[-1]["status"]=="Held" and jobs[-2]["status"]=="Held"
        else:raise AssertionError(condition)
        print(int(ok))
elif phase=="c06-assert":
    expected=sys.argv[3]
    with dbopen() as db:
        r=room(db);jobs=r["jobs"]
        counts={name:db.execute("SELECT count(*) FROM tasks WHERE title=?",(name,)).fetchone()[0] for name in ["C06 exact task","C06 rejected","C06 stopped","C06 disjoint","C06 off","C06 stale","C06 pending"]}
        notes=db.execute("SELECT id,body,project_id FROM notes WHERE title='C06 exact note'").fetchall()
        exact_history(db)
        assert all(v==0 for k,v in counts.items() if k!="C06 exact task"),counts
        if expected=="before-task":
            assert counts["C06 exact task"]==0 and not notes and jobs[-1]["action"]["state"]=="Pending"
        elif expected=="task":
            assert counts["C06 exact task"]==1 and not notes
            task=db.execute("SELECT id,project_id FROM tasks WHERE title='C06 exact task'").fetchone()
            a=jobs[0]["action"];assert a["state"]["Accepted"]["id"]==task[0] and task[1]==101
            assert a["scope"]["project"]["id"]==101 and a["request"]=={"kind":"create_task","title":"C06 exact task"}
        elif expected=="before-note":
            assert counts["C06 exact task"]==1 and not notes and jobs[-1]["action"]["state"]=="Pending"
        elif expected=="note":
            assert counts["C06 exact task"]==1 and len(notes)==1
            a=jobs[1]["action"];assert a["state"]["Accepted"]["id"]==notes[0][0] and notes[0][1:] == ("Exact line one\nExact line two",101)
            assert a["request"]=={"kind":"create_note","title":"C06 exact note","body":"Exact line one\nExact line two"}
        elif expected in ("reject","stop","stale","pending","interrupted"):
            assert counts["C06 exact task"]==1 and len(notes)==1
            assert jobs[-1]["action"]["state"]=={"reject":"Rejected","stop":"Stopped","stale":"Stale","pending":"Pending","interrupted":"Interrupted"}[expected]
        elif expected in ("disjoint","off","bad"):
            assert counts["C06 exact task"]==1 and len(notes)==1 and jobs[-1].get("action") is None
            if expected!="bad":assert jobs[-1]["error"]
        else:raise AssertionError(expected)
        if expected=="interrupted":
            assert [j.get("action",{}).get("state") for j in jobs if j.get("action")][:4][2:]==["Rejected","Stopped"]
            assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
            trace=calls()
            assert [c["prompt"] for c in trace]==["C06_TASK","C06_NOTE","C06_REJECT","C06_STOP","C06_DISJOINT","C06_DISJOINT_CHILD","C06_OFF","C06_BAD","C06_STALE","C06_PENDING"]
            assert [c["model"] for c in trace]==["two","two","leader","leader","leader","three","four","leader","leader","three"]
            for call in trace:
                all_=json.dumps(call["messages"])
                for private in ["PRIVATE_GROUP_ORDINARY_777","PRIVATE_GROUP_ANSWER_777","PRIVATE_GROUP_NOTE_777","private scope one","private scope two"]:
                    assert private not in all_,private
            pathlib.Path("group-c06-restart.json").write_text(json.dumps(r,indent=2),encoding="utf-8")
        print("PASS C06 "+expected+" exact DB/item/receipt/ordinary history")
elif phase=="archive-live":
    with dbopen() as db:
        db.execute("UPDATE projects SET status='archived' WHERE id=101")
    print("PASS synthetic external project change before real Accept")
elif phase=="chain":
    with dbopen() as db:
        r=room(db);jobs=r["jobs"]
        assert [j["to"]["id"] for j in jobs]==[0,21,22,23,0],jobs
        assert [j["chain"] for j in jobs]==[[0],[0,21],[0,21,22],[0,21,22,23],[0]],jobs
        assert all(j["status"]=="Done" for j in jobs)
        assert [j["to"]["color"] for j in jobs[:4]]==[[255,159,90],[63,199,119],[127,154,182],[166,138,165]]
        assert [j["parent"] for j in jobs]==[None,1,2,3,4]
        assert all(j["decision"]=="Accepted" for j in jobs[:4]) and jobs[3]["proposed"]["capped"]
        assert r["proposal"] is None
        assert [c["prompt"] for c in calls()]==["GROUP_START","GROUP_HOP_ONE","GROUP_HOP_TWO","GROUP_HOP_THREE","GROUP_CONTINUE"]
        for call,expected,role in zip(calls(),["leader","two","three","four","leader"],["LEADER_GROUP_ROLE","TWO_GROUP_ROLE","THREE_GROUP_ROLE","FOUR_GROUP_ROLE","LEADER_GROUP_ROLE"]):
            all_=json.dumps(call["messages"]);assert call["model"]==expected and role in all_
            for private in ["PRIVATE_GROUP_ORDINARY_777","PRIVATE_GROUP_ANSWER_777","PRIVATE_GROUP_NOTE_777","LEADER_GROUP_ROLE","TWO_GROUP_ROLE","THREE_GROUP_ROLE","FOUR_GROUP_ROLE"]:
                if private!=role:assert private not in all_,private
        exact_history(db);pathlib.Path("group-chain.json").write_text(json.dumps(r,indent=2),encoding="utf-8")
    print("PASS actual group 0 -> 21 -> 22 -> 23 (3 hops), fresh Continue, exact roles/colors/order/model/consent and privacy")
elif phase=="stop":
    click=int(sys.argv[3]);deadline=time.monotonic()+3;disconnected=[]
    while time.monotonic()<deadline:
        disconnected=[r for r in events() if r["event"]=="disconnect" and r["prompt"]=="DELAY_STOP"]
        if disconnected:break
        time.sleep(.02)
    assert disconnected,"actual stopped process socket did not close"
    delay=disconnected[0]["ms"]-click;assert 0<=delay<=1000,delay
    with dbopen() as db:
        r=room(db);assert r["jobs"][-1]["status"]=="Stopped" and r["jobs"][-1]["answer"] is None;exact_history(db)
    print("PASS real worker socket disconnected in",delay,"ms after actual Stop; provider-side billing not asserted")
elif phase=="restart":
    with dbopen() as db:
        r=room(db);jobs=r["jobs"]
        before=json.loads(pathlib.Path("group-chain.json").read_text())["jobs"]
        assert jobs[:5]==before
        assert jobs[-3]["status"]=="Stopped" and jobs[-2]["status"]=="Held" and jobs[-1]["status"]=="Held"
        assert len(calls())==7,[c["prompt"] for c in calls()]
        assert not any(c["prompt"]=="SHOULD_NOT_REPLAY" for c in calls())
        exact_history(db);assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
        pathlib.Path("group-restart.json").write_text(json.dumps(r,indent=2),encoding="utf-8")
    print("PASS exact original group + ordinary history retained, interrupted queued/running held, no provider replay")
else:raise AssertionError(phase)
