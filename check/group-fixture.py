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
elif phase=="source-id":
    with dbopen() as db:
        rows=db.execute("SELECT id FROM tasks WHERE title=?",(sys.argv[3],)).fetchall()
        assert len(rows)==1
        print(rows[0][0])
elif phase in ("source-tamper","source-untamper"):
    with dbopen() as db:
        delta=1 if phase=="source-tamper" else -1
        assert db.execute("UPDATE tasks SET created_at=created_at+? WHERE title=?",(delta,sys.argv[3])).rowcount==1
elif phase=="rootpin":
    expected=sys.argv[3]
    with dbopen() as db:
        raw=read(db,key);r=json.loads(raw);jobs=r["jobs"]
        exact_history(db)
        def task(name):
            return db.execute("SELECT id,created_at,project_id FROM tasks WHERE title=?",(name,)).fetchall()
        def only(name):
            rows=task(name);assert len(rows)==1,(name,rows);return rows[0]
        def bound(job,name):
            a=job["action"];item=only(name);o=a["origin"];rec=a["receipt"]
            assert len(o["root"])==len(o["room"])==len(a["fingerprint"])==len(rec["digest"])==64
            assert o["room"]==r["identity"] and a["state"]["Accepted"]["id"]==item[0] and rec["item_created"]==item[1]
            assert a["request"]["title"]==name and item[2]==101
            return a
        if expected=="legacy":
            assert len(jobs)==1 and "identity" not in r
            a=jobs[0]["action"];assert "origin" not in a and "receipt" not in a and a["state"]["Accepted"]["id"]==only("ROOTPIN legacy task")[0]
            pathlib.Path("group-legacy-audit.json").write_text(raw,encoding="utf-8")
        elif expected=="legacy-upgrade":
            assert raw==pathlib.Path("group-legacy-audit.json").read_text(encoding="utf-8")
            assert "identity" not in r and "origin" not in jobs[0]["action"] and "receipt" not in jobs[0]["action"]
            only("ROOTPIN legacy task")
        elif expected=="source-pending":
            assert len(jobs)==2 and not task("ROOTPIN source task")
            a=jobs[1]["action"];assert a["state"]=="Pending" and "receipt" not in a and a["origin"]["room"]==r["identity"]
            assert len(a["origin"]["root"])==64
            old=json.loads(pathlib.Path("group-legacy-audit.json").read_text(encoding="utf-8"))
            assert jobs[0]==old["jobs"][0]
            pathlib.Path("group-source-preview.json").write_text(json.dumps(a),encoding="utf-8")
        elif expected=="source-accepted":
            a=bound(jobs[1],"ROOTPIN source task")
            preview=json.loads(pathlib.Path("group-source-preview.json").read_text(encoding="utf-8"))
            assert a["origin"]==preview["origin"] and a["fingerprint"]==preview["fingerprint"]
        elif expected=="before-restore":
            assert len(jobs)==3 and jobs[2]["action"]["state"]=="Pending" and not task("ROOTPIN pending task")
            bound(jobs[1],"ROOTPIN source task")
            pathlib.Path("group-rootpin-before-copy.json").write_text(raw,encoding="utf-8")
        elif expected=="source-unchanged":
            assert raw==pathlib.Path("group-rootpin-before-copy.json").read_text(encoding="utf-8")
            assert not task("ROOTPIN pending task") and not task("ROOTPIN fork task")
        elif expected in ("fork-interrupted","fork-accepted"):
            old=json.loads(pathlib.Path("group-rootpin-before-copy.json").read_text(encoding="utf-8"))
            assert r["identity"]==old["identity"] and jobs[:2]==old["jobs"][:2]
            assert jobs[2]["action"]["state"]=="Interrupted" and not task("ROOTPIN pending task")
            only("ROOTPIN legacy task");bound(jobs[1],"ROOTPIN source task")
            if expected=="fork-interrupted":assert len(jobs)==3 and not task("ROOTPIN fork task")
            else:
                assert len(jobs)==4
                new=bound(jobs[3],"ROOTPIN fork task")
                assert new["origin"]["root"]!=old["jobs"][1]["action"]["origin"]["root"]
                assert new["origin"]["room"]==old["jobs"][1]["action"]["origin"]["room"]
                assert new["receipt"]["digest"]!=old["jobs"][1]["action"]["receipt"]["digest"]
                trace=calls();assert [x["prompt"] for x in trace]==["ROOTPIN_LEGACY","ROOTPIN_SOURCE","ROOTPIN_PENDING","ROOTPIN_FORK"]
                for x in trace:
                    all_=json.dumps(x["messages"])
                    for private in ["PRIVATE_GROUP_ORDINARY_777","PRIVATE_GROUP_ANSWER_777","PRIVATE_GROUP_NOTE_777","private scope one","private scope two"]:
                        assert private not in all_,private
                pathlib.Path("group-rootpin-fork.json").write_text(raw,encoding="utf-8")
        else:raise AssertionError(expected)
        assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
        print("PASS ROOTPIN "+expected+" exact actual group audit/item/root receipt")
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
