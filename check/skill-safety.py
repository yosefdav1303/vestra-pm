"""Installed Windows skill review assertions. All paths and replies are synthetic."""
import pathlib,sys,sqlite3,time,json,hashlib,tempfile
dbp=pathlib.Path(sys.argv[1]); phase=sys.argv[2]
assert dbp.is_file()
root=dbp.parent.parent
db=sqlite3.connect(dbp,timeout=20)
db.row_factory=sqlite3.Row
def set_(k,v):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def count(q,args=()):
    return db.execute(q,args).fetchone()[0]
def logs():
    f=pathlib.Path("skill-model.jsonl")
    return [json.loads(l) for l in f.read_text(encoding="utf-8").splitlines()] if f.exists() else []
def history():
    raw=db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
    return json.loads(raw[0]) if raw else {}
def bot_history(id):
    key="native.chats" if not id else f"native.chats.bot.{id}"
    row=db.execute("SELECT value FROM settings WHERE key=?",(key,)).fetchone()
    return json.loads(row[0]) if row else {}
def active():
    return count("SELECT COUNT(*) FROM bot_skills WHERE bot=0 AND active IS NOT NULL")
def text(rows):
    return json.dumps(rows,ensure_ascii=False)
if phase=="seed":
    assert not count("SELECT COUNT(*) FROM settings WHERE key='skill.uat.synthetic'"),"not fresh synthetic workspace"
    for k,v in {"skill.uat.synthetic":"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.learns":"auto"}.items():set_(k,v)
    set_("native.chats",json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic skill QA","folder":"","turns":[[True,"Synthetic QA only"],[False,"Ready for synthetic test."]]}],"archived":[],"current":1}))
    db.commit()
    skills=root/"bots"/"0"/"skills";skills.mkdir(parents=True,exist_ok=True)
    valid=skills/"valid";valid.mkdir()
    (valid/"SKILL.md").write_text("---\nname: Valid\ndescription: A harmless QA skill\n---\nVALID_SKILL_QA_731\n",encoding="utf-8")
    outside=pathlib.Path(tempfile.mkdtemp(prefix="vestra-skill-uat-"))
    (outside/"SKILL.md").write_text("---\nname: Outside\n---\nOUTSIDE_SKILL_QA_964\n",encoding="utf-8")
    bad=skills/"bad";bad.mkdir()
    (bad/"SKILL.md").symlink_to(outside/"SKILL.md")
    (valid/"AGENTS.md").symlink_to(outside/"SKILL.md")
    (skills/"alias").symlink_to(outside,target_is_directory=True)
    assert (bad/"SKILL.md").is_symlink() and (skills/"alias").is_symlink()
    orphan=root/"bots"/"1"/"skills"/"orphan"
    orphan.mkdir(parents=True,exist_ok=True)
    (orphan/"SKILL.md").write_text("---\nname: Orphan\n---\nORPHAN_OWNER_QA_MARKER\n",encoding="utf-8")
    print("PASS synthetic skill fixtures created (including real linked file and directory)")
elif phase=="paths":
    rows=logs();assert len(rows)==3,[(r["case"],r["response"]) for r in rows]
    assert [r["case"] for r in rows]==["/valid qa","/bad qa","/alias qa"]
    assert "VALID_SKILL_QA_731" in text(rows[0]["messages"])
    assert "OUTSIDE_SKILL_QA_964" not in text(rows),"outside content reached provider"
    assert "VALID_SKILL_QA_731" not in text(rows[1]["messages"])
    print("INSTALLED_SCOPE_PATH_PASS valid skill in actual provider payload; linked file and directory outside text absent")
elif phase in ("auto","restart"):
    assert active()==0
    assert count("SELECT COUNT(*) FROM bot_corrections WHERE bot=0")==3
    rows=logs()
    assert len(rows)==9,[(r["case"],r["response"]) for r in rows]
    assert "OUTSIDE_SKILL_QA_964" not in text(rows)
    assert "QA AUTO FIX C" in text(history())
    if phase=="auto":
        pathlib.Path("skill-history-before.json").write_text(json.dumps(history(),sort_keys=True),encoding="utf-8")
    else:
        before=json.loads(pathlib.Path("skill-history-before.json").read_text(encoding="utf-8"))
        assert history()==before,"restart changed synthetic history"
    print("INSTALLED_AUTO_REVIEW_BLOCK_PASS",phase,"three corrections retained, zero active skill writes or separate background model call")
elif phase=="manual":
    # Synthetic fixture parameter: same existing history, Ask mode explicit test setting.
    set_("bot.learns","ask");db.commit()
elif phase=="ask_wait":
    assert active()==0
    assert count("SELECT COUNT(*) FROM bot_lessons WHERE bot=0 AND state=0")==1
    assert len(logs())==15
    assert "from now on?" in text(history()).lower(),history()
    print("PASS explicit Ask awaiting user approval")
elif phase=="ask_approved":
    assert active()==1
    row=db.execute("SELECT v.* FROM bot_skill_versions v JOIN bot_skills s ON s.id=v.skill WHERE s.bot=0 AND s.active=v.version").fetchone()
    body=json.loads(row["body"])
    assert body["steps"]==["Put decisions first instead","Use names in short lines","Always list risks last"],body
    assert row["approved"]==1 and row["version"]==1
    assert len(logs())==15,"approval unexpectedly transmitted a second learning request"
    assert "OUTSIDE_SKILL_QA_964" not in text(logs())
    print("INSTALLED_MANUAL_APPROVAL_PASS exact explicit typed steps, one version, no background model rewrite")
elif phase=="former_created":
    row=db.execute("SELECT id FROM bots WHERE name='Former owner' AND archived=0").fetchone()
    assert row and row[0]>1,"orphan directory must remain reserved"
    owner=row[0]
    path=root/"bots"/str(owner)/"skills"/"owner-only"/"SKILL.md"
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text("---\nname: Owner only\n---\nFORMER_OWNER_QA_MARKER\n",encoding="utf-8")
    orphan=root/"bots"/"1"/"skills"/"orphan"/"SKILL.md"
    pathlib.Path("skill-identity.json").write_text(json.dumps({"owner":owner,"file":hashlib.sha256(path.read_bytes()).hexdigest(),"orphan":hashlib.sha256(orphan.read_bytes()).hexdigest()}),encoding="utf-8")
    print("PASS created former owner",owner,"without taking legacy orphan path")
elif phase=="former_read":
    rows=logs()
    assert rows[-2]["case"]=="/orphan qa former" and "ORPHAN_OWNER_QA_MARKER" not in text(rows[-2])
    assert rows[-1]["case"]=="/owner-only qa former" and "FORMER_OWNER_QA_MARKER" in text(rows[-1]["messages"])
    expected=json.loads(pathlib.Path("skill-identity.json").read_text(encoding="utf-8"))
    assert "You are Former owner" in text(rows[-1]["messages"])
    assert "QA FORMER OWNER RESPONSE" in text(bot_history(expected["owner"]))
    print("PASS actual old owner reads its own skill, not prior orphan")
elif phase=="former_deleted":
    expected=json.loads(pathlib.Path("skill-identity.json").read_text(encoding="utf-8"))
    assert not db.execute("SELECT 1 FROM bots WHERE id=?",(expected["owner"],)).fetchone()
    assert not bot_history(expected["owner"]),"deleted bot chat settings unexpectedly remain"
    path=root/"bots"/str(expected["owner"])/"skills"/"owner-only"/"SKILL.md"
    assert hashlib.sha256(path.read_bytes()).hexdigest()==expected["file"],"old skill bytes were deleted/changed"
elif phase=="new_owner":
    expected=json.loads(pathlib.Path("skill-identity.json").read_text(encoding="utf-8"))
    row=db.execute("SELECT id FROM bots WHERE name='New owner' AND archived=0").fetchone()
    assert row and row[0]>expected["owner"],"new bot reused deleted owner's ID"
    path=root/"bots"/str(expected["owner"])/"skills"/"owner-only"/"SKILL.md"
    orphan=root/"bots"/"1"/"skills"/"orphan"/"SKILL.md"
    assert hashlib.sha256(path.read_bytes()).hexdigest()==expected["file"]
    assert hashlib.sha256(orphan.read_bytes()).hexdigest()==expected["orphan"]
    rows=logs()
    assert rows[-1]["case"]=="/owner-only qa fresh" and "FORMER_OWNER_QA_MARKER" not in text(rows[-1])
    assert "You are New owner" in text(rows[-1]["messages"])
    fresh=text(bot_history(row[0]));assert "QA NEW OWNER RESPONSE" in fresh and "QA FORMER OWNER RESPONSE" not in fresh
    assert "ORPHAN_OWNER_QA_MARKER" not in text(rows)
    assert len(rows)==18
    print("INSTALLED_BOT_IDENTITY_ISOLATION_PASS old",expected["owner"],"new",row[0],"old files byte-identical; no old marker in new provider payload")
else: raise AssertionError(phase)
