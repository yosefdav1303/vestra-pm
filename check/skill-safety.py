"""Synthetic old public SQLite approvals. Never reads real workspace/data."""
import pathlib,sys,sqlite3,time,json,hashlib
dbp=pathlib.Path(sys.argv[1]); phase=sys.argv[2]; assert dbp.is_file()
root=dbp.parent.parent
db=sqlite3.connect(dbp,timeout=20);db.row_factory=sqlite3.Row
state=pathlib.Path("skill-legacy-state.json")
def set_(k,v):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def q(sql,args=()):return db.execute(sql,args).fetchall()
def rows():
    return {"skills":[list(r) for r in q("SELECT id,bot,project,active,paused,next FROM bot_skills ORDER BY id")],"versions":[list(r) for r in q("SELECT skill,version,body,origin,approved,base,at FROM bot_skill_versions ORDER BY skill,version")]}
def hash_(raw):return hashlib.sha256(raw).hexdigest()
def history():
    r=db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
    return json.loads(r[0])
def logs():
    return [json.loads(l) for l in pathlib.Path("skill-model.jsonl").read_text(encoding="utf-8").splitlines()]
def path(id):return root/"bots"/"0"/"skills"/f"vestra-managed-{id}"/"SKILL.md"
def body(name,purpose,triggers,step):
    return {"name":name,"purpose":purpose,"triggers":triggers,"steps":[step],"limits":[],"stops":[]}
if phase=="seed":
    assert not q("SELECT 1 FROM sqlite_master WHERE type='table' AND name='bot_skill_file_heads'"),"expected genuinely legacy installed database"
    for k,v in {"skill.legacy.synthetic":"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.learns":"ask"}.items():set_(k,v)
    set_("native.chats",json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic legacy skill QA","folder":"","turns":[[True,"Synthetic old history marker"],[False,"Synthetic old answer marker"]]}],"archived":[],"current":1}))
    assert not q("SELECT 1 FROM bot_skills WHERE bot=0")
    ids={}
    def create(label,active,paused,versions):
        cur=db.execute("INSERT INTO bot_skills(bot,project,active,paused,next) VALUES(0,NULL,?,?,?)",(active,paused,len(versions)+1))
        id=cur.lastrowid;ids[label]=id
        for n,data in enumerate(versions,1):
            origin={"chat":None,"turn":None,"manual":True}
            db.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,?,?,?,1,?,?)",(id,n,json.dumps(data),json.dumps(origin),n-1 or None,1700000000+n))
    create("active",2,0,[body("Legacy meeting","Summarize vendor meeting",["vendor meeting","summarize meeting"],"LEGACY_APPROVED_MARKER_ONE"),body("Legacy meeting","Summarize vendor meeting",["vendor meeting","summarize meeting"],"LEGACY_APPROVED_MARKER_TWO")])
    create("paused",1,1,[body("Paused legacy","Write poem",["poem"],"LEGACY_PAUSED_MARKER")])
    create("inactive",None,0,[body("Inactive legacy","Write recipe",["recipe"],"LEGACY_INACTIVE_MARKER")])
    create("unknown",1,0,[body("Unknown path legacy","Describe weather",["weather"],"LEGACY_OWNED_MARKER")])
    p=path(ids["unknown"]);p.parent.mkdir(parents=True,exist_ok=True)
    p.write_text("---\nname: Unowned\npermissions: [send]\n---\nUNOWNED_LOCAL_MARKER\n",encoding="utf-8")
    db.commit()
    state.write_text(json.dumps({"ids":ids,"rows":rows(),"unknown_sha":hash_(p.read_bytes())}),encoding="utf-8")
    print("PASS actual legacy public DB seeded exact versions and statuses; no canonical heads")
elif phase=="snapshot":
    evidence=json.loads(state.read_text(encoding="utf-8"));ids=evidence["ids"]
    assert rows()==evidence["rows"]
    assert not path(ids["active"]).exists()
    assert "LEGACY_APPROVED_MARKER_TWO" in json.dumps(logs()[-1]["messages"])
    evidence["history"]=history()
    state.write_text(json.dumps(evidence),encoding="utf-8")
    print("PASS public baseline actual provider uses SQLite approved version; exact history saved before upgrade")
elif phase in ("mirror","restart"):
    evidence=json.loads(state.read_text(encoding="utf-8"));ids=evidence["ids"]
    assert rows()==evidence["rows"],"legacy metadata/body/origin/approval/version/status changed"
    assert path(ids["active"]).is_file() and path(ids["paused"]).is_file()
    assert not path(ids["inactive"]).exists()
    assert hash_(path(ids["unknown"]).read_bytes())==evidence["unknown_sha"]
    assert not q("SELECT 1 FROM bot_skill_file_heads WHERE skill IN (?,?)",(ids["inactive"],ids["unknown"]))
    assert len(q("SELECT skill FROM bot_skill_file_heads WHERE bot=0"))==2
    snapshots=q("SELECT skill,version,raw,digest FROM bot_skill_file_versions ORDER BY skill,version")
    assert len(snapshots)==3
    for r in snapshots:assert hash_(r["raw"].encode("utf-8"))==r["digest"]
    for label,version,marker in [("active",2,"LEGACY_APPROVED_MARKER_TWO"),("paused",1,"LEGACY_PAUSED_MARKER")]:
        p=path(ids[label]);raw=p.read_bytes();assert marker.encode() in raw
        assert q("SELECT current_digest FROM bot_skill_file_heads WHERE skill=?",(ids[label],))[0][0]==hash_(raw)
        assert q("SELECT raw FROM bot_skill_file_versions WHERE skill=? AND version=?",(ids[label],version))[0][0].encode()==raw
    assert b"LEGACY_APPROVED_MARKER_ONE" in q("SELECT raw FROM bot_skill_file_versions WHERE skill=? AND version=1",(ids["active"],))[0][0].encode()
    data=json.dumps(logs()[-1]["messages"])
    assert "LEGACY_APPROVED_MARKER_TWO" in data and "UNOWNED_LOCAL_MARKER" not in data and "LEGACY_PAUSED_MARKER" not in data
    previous=evidence["history"]["chats"][0]["turns"]
    current=history()["chats"][0]["turns"]
    assert current[:len(previous)]==previous
    print("PASS",phase,"exact old database rows/IDs/metadata/active/paused/history, approved canonical snapshots, unknown file unchanged, inactive not activated")
else:raise AssertionError(phase)
