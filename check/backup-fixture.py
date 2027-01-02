"""Synthetic installed-only backup fixture and exact logical/file assertions."""
import hashlib
import json
import pathlib
import sqlite3
import sys
import time

phase=sys.argv[1]
root=pathlib.Path(sys.argv[2])
dbp=root/".vestra"/"workspace.db"
MARKER="skill.backup.uat.synthetic"
ATTACH=b"synthetic installed restore attachment QA 419\n"
ACTIVE=91
PAUSED=92
def sha(data):return hashlib.sha256(data).hexdigest()
def dbopen():return sqlite3.connect(dbp,timeout=20)
def canonical(skill):return root/"bots"/"0"/"skills"/f"vestra-managed-{skill}"/"SKILL.md"
def set_(db,k,v):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def body(skill,version):
    active=skill==ACTIVE
    marker=f"QA_BACKUP_{'ACTIVE' if active else 'PAUSED'}_V{version}_419"
    return {"name":f"Synthetic {'active' if active else 'paused'}","purpose":"Synthetic backup review", "triggers":["Write a poem about rain" if active else "Summarize vendor meeting"],"steps":[f"Include {marker}"],"limits":["Use only supplied synthetic text"],"stops":[]}
def raw(body,version):
    out=f'---\nname: {json.dumps(body["name"])}\ndescription: {json.dumps(body["purpose"])}\nversion: {version}\npermissions: []\n---\n'
    for heading,key in [("Applies when","triggers"),("Steps","steps"),("Limits","limits"),("Stop and ask","stops")]:
        if body[key]:out+=f"\n## {heading}\n"+"".join(f"- {line}\n" for line in body[key])
    return out
def state(db):
    def rows(q):return [list(r) for r in db.execute(q).fetchall()]
    saved=db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
    history=json.loads(saved[0])
    chats={str(c["id"]):{"title":c["title"],"turns":c["turns"],"attachments":c.get("attachments",[])} for c in history["chats"]}
    original=db.execute("SELECT value FROM settings WHERE key='native.chats.before-single-timeline'").fetchone()
    mapping=db.execute("SELECT value FROM settings WHERE key='native.chats.single-timeline-map'").fetchone()
    expected=json.loads(pathlib.Path("backup-seed-history.json").read_text(encoding="utf-8"))
    observed={"chats":chats,"original":json.loads(original[0]) if original else None,"original_raw_sha":sha(original[0].encode("utf-8")) if original else None,"mapping":json.loads(mapping[0]) if mapping else None,
              "legacy_files":{name:sha((root/".vestra"/name).read_bytes()) for name in ["assistant-history.json","assistant-history.json.tmp","assistant-history.json.bak"] if (root/".vestra"/name).is_file()}}
    pathlib.Path("backup-observed-history.json").write_text(json.dumps(observed,sort_keys=True),encoding="utf-8")
    assert observed["original"]==expected["original"] and observed["original_raw_sha"]==expected["original_raw_sha"], observed
    assert observed["mapping"]=={"timeline":3,"origins":{"1":{"offset":0,"count":2},"2":{"offset":2,"count":2}}}, observed
    assert observed["legacy_files"]==expected["legacy_files"], observed
    turns=[turn for chat in expected["original"]["chats"] for turn in chat["turns"]]
    assert list(chats)==["3"] and chats["3"]["turns"][:4]==turns, observed
    assert chats["3"]["attachments"]==[{"name":"backup-fixture.txt","path":"Files/backup-fixture.txt"}], observed
    assert db.execute("SELECT COUNT(*) FROM settings WHERE key LIKE 'native.chats.before-single-timeline-%'").fetchone()[0]==0
    files={}
    for skill in [ACTIVE,PAUSED]:
        path=canonical(skill); assert path.is_file(),f"canonical {skill} missing at {root}"
        data=path.read_bytes(); digest=sha(data)
        head=db.execute("SELECT current_digest FROM bot_skill_file_heads WHERE bot=0 AND skill=?",(skill,)).fetchone()[0]
        approved=db.execute("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=? AND version=2",(skill,)).fetchone()
        assert digest==head==approved[1] and data==approved[0].encode("utf-8")
        assert data==raw(body(skill,2),2).encode("utf-8")
        files[str(skill)]=digest
    attachment=root/"Files"/"backup-fixture.txt"
    assert attachment.read_bytes()==ATTACH
    assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
    return {"skills":rows("SELECT id,bot,project,active,paused,next FROM bot_skills WHERE id IN (91,92) ORDER BY id"),
        "versions":rows("SELECT skill,version,body,origin,approved,base,at FROM bot_skill_versions WHERE skill IN (91,92) ORDER BY skill,version"),
        "raw_versions":rows("SELECT skill,version,raw,digest FROM bot_skill_file_versions WHERE skill IN (91,92) ORDER BY skill,version"),
        "heads":rows("SELECT skill,bot,current_digest FROM bot_skill_file_heads WHERE skill IN (91,92) ORDER BY skill"),
        "changelog":rows("SELECT skill,version,base,operation,at FROM bot_skill_changelog WHERE skill IN (91,92) ORDER BY id"),
        "file_sha":files,"attachment_sha":sha(attachment.read_bytes()),
        "attachment_row":rows("SELECT id,name,relative_path,size_bytes,external_path FROM file_assets WHERE relative_path='Files/backup-fixture.txt'"),
        "chats":chats,"original_history":observed["original"],"original_raw_sha":observed["original_raw_sha"],"origin_map":observed["mapping"],"legacy_files":observed["legacy_files"]}
def verify(db,allow_appended=False):
    baseline=json.loads(pathlib.Path("backup-baseline.json").read_text(encoding="utf-8"))
    actual=state(db)
    if allow_appended:
        for id,old in baseline["chats"].items():
            assert actual["chats"][id]["title"]==old["title"]
            assert actual["chats"][id]["attachments"]==old["attachments"]
            assert actual["chats"][id]["turns"][:len(old["turns"])]==old["turns"]
        actual["chats"]=baseline["chats"]
    assert actual==baseline,"approved version/ownership/attachment/history baseline differs"
    print(f"PASS exact logical history, approved active+paused versions, canonical SHA256, attachment in {root}")
if phase=="init":
    for folder in ["Notes","Projects","Files","Exports",".vestra"]:
        (root/folder).mkdir(parents=True,exist_ok=True)
    assert not dbp.exists(),"not fresh synthetic workspace"
    sqlite3.connect(dbp).close()
elif phase=="seed":
    with dbopen() as db:
        assert db.execute("SELECT MAX(version) FROM schema_migrations").fetchone()[0]>0
        assert db.execute("SELECT COUNT(*) FROM settings WHERE key=?",(MARKER,)).fetchone()[0]==0
        for k,v in {MARKER:"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","backup.auto_enabled":"false","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.learns":"ask"}.items():set_(db,k,v)
        set_(db,"native.chats",json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic history A","folder":"","turns":[[True,"Synthetic old question A"],[False,"Synthetic old answer A"]]},{"id":2,"title":"Synthetic history B","folder":"","attachments":[{"name":"backup-fixture.txt","path":"Files/backup-fixture.txt"}],"turns":[[True,"Synthetic old question B"],[False,"Synthetic old answer B"]]}],"archived":[],"current":1}))
        for skill in [ACTIVE,PAUSED]:
            db.execute("INSERT INTO bot_skills(id,bot,project,active,paused,next) VALUES(?,0,NULL,2,?,3)",(skill,int(skill==PAUSED)))
            for v in [1,2]:
                b=body(skill,v);text=raw(b,v);digest=sha(text.encode("utf-8"))
                db.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,?,?,?,1,?,?)",(skill,v,json.dumps(b),json.dumps({"chat":None,"turn":None,"manual":True}),None if v==1 else 1,v))
                db.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?,?,?,?)",(skill,v,text,digest))
                db.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?,?,?,?,?)",(skill,v,None if v==1 else 1,"publish",v))
            db.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?,0,?)",(skill,digest))
            path=canonical(skill);path.parent.mkdir(parents=True,exist_ok=False);path.write_bytes(text.encode("utf-8"))
        (root/"Files"/"backup-fixture.txt").write_bytes(ATTACH)
        db.execute("INSERT INTO file_assets(name,relative_path,mime_type,size_bytes,folder,created_at,updated_at,external_path) VALUES(?,?,?,?,?,1,1,'')",("backup-fixture.txt","Files/backup-fixture.txt","text/plain",len(ATTACH),"Files"))
    with dbopen() as db:
        raw_original=db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0]
        original=json.loads(raw_original)
        evidence={"original":original,"original_raw_sha":sha(raw_original.encode("utf-8")),"legacy_files":{name:sha((root/".vestra"/name).read_bytes()) for name in ["assistant-history.json","assistant-history.json.tmp","assistant-history.json.bak"] if (root/".vestra"/name).is_file()}}
        pathlib.Path("backup-seed-history.json").write_text(json.dumps(evidence,sort_keys=True),encoding="utf-8")
    print("Synthetic fixture seeded in actual migrated app database; two approved versions each, one paused, two historic chats.")
elif phase=="seed-hold":
    # Exact durable prepared publication copied from a synthetic active v2.
    # The new v3 is not approved; it must never become canonical at the fresh root.
    with dbopen() as db:
        b=body(ACTIVE,3); pending=raw(b,3)
        prior=sha(raw(body(ACTIVE,2),2).encode("utf-8"))
        db.execute("INSERT INTO bot_skill_file_journal(skill,bot,base,expected_next,expected_digest,version,raw,digest,operation,created) VALUES(?,0,2,3,?,3,?,?,'publish',1)",(ACTIVE,prior,pending,sha(pending.encode("utf-8"))))
        db.row_factory=sqlite3.Row
        journal=dict(db.execute("SELECT * FROM bot_skill_file_journal WHERE skill=?",(ACTIVE,)).fetchone())
        pathlib.Path("backup-pending-authority.json").write_text(json.dumps({"source":str(root.resolve()),"journal":journal},sort_keys=True),encoding="utf-8")
    print("Seeded exact synthetic prepared publish after prior approved v2 baseline.")
elif phase=="baseline":
    with dbopen() as db:
        result=state(db);assert result["skills"]==[[91,0,None,2,0,3],[92,0,None,2,1,3]]
        pathlib.Path("backup-baseline.json").write_text(json.dumps(result,sort_keys=True),encoding="utf-8")
    print("Baseline exact approved canonical hashes, 4 approved versions, 2 old chats, attachment")
elif phase in ("verify","verify-dispatch"):
    with dbopen() as db:
        verify(db,phase=="verify-dispatch")
        authority=json.loads(pathlib.Path("backup-pending-authority.json").read_text(encoding="utf-8"))
        db.row_factory=sqlite3.Row
        live=[dict(r) for r in db.execute("SELECT * FROM bot_skill_file_journal WHERE skill=?",(ACTIVE,))]
        assert not (root/".vestra"/"skill-fork.pending").exists(),"finalized root marker still present"
        if str(root.resolve())==authority["source"]:
            assert live==[authority["journal"]],live
            print("PASS original prepared publication row unchanged")
        else:
            assert live==[],live
            held=[json.loads(r[0]) for r in db.execute("SELECT payload FROM bot_skill_fork_holds WHERE source_table='bot_skill_file_journal'")]
            assert authority["journal"] in held,held
            assert db.execute("SELECT COUNT(*) FROM bot_skill_versions WHERE skill=? AND version=3",(ACTIVE,)).fetchone()[0]==0
            print("PASS copied prepared authority archived byte-exact; prior approved v2 preserved and no live replay")
        db.row_factory=None
        if phase=="verify-dispatch":
            logs=[json.loads(line) for line in pathlib.Path("backup-model.jsonl").read_text(encoding="utf-8").splitlines()]
            assert len(logs)==2,len(logs)
            active=json.dumps(logs[0]["messages"])
            paused=json.dumps(logs[1]["messages"])
            assert "QA_BACKUP_ACTIVE_V2_419" in active and "QA_BACKUP_ACTIVE_V1_419" not in active
            assert "QA_BACKUP_PAUSED_V2_419" not in active and "QA_BACKUP_PAUSED_V2_419" not in paused
            held=db.execute("SELECT version,raw_digest FROM bot_skill_uses WHERE bot=0 AND skill=91 ORDER BY id").fetchall()
            assert held==[(2,sha(raw(body(ACTIVE,2),2).encode("utf-8")))],held
            assert db.execute("SELECT COUNT(*) FROM bot_skill_uses WHERE skill=92").fetchone()[0]==0
            print("PASS actual local mock dispatch uses approved canonical version 2; paused skill not dispatched/scored")
else:raise AssertionError(phase)
