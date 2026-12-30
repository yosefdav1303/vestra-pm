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
elif phase in ("explicit_pending","explicit_restart"):
    assert active()==0
    assert count("SELECT COUNT(*) FROM bot_corrections WHERE bot=0")==1
    rows=logs()
    assert len(rows)==5,[(r["case"],r["response"]) for r in rows]
    row=db.execute("SELECT id,body,correction_ids FROM bot_skill_review_candidates WHERE bot=0 AND state='pending'").fetchone()
    assert row and len(json.loads(row["correction_ids"]))==1
    assert count("SELECT COUNT(*) FROM bot_skill_review_candidates WHERE bot=0 AND state='pending'")==1
    assert "exactly 3 bullets" in row["body"]
    assert count("SELECT COUNT(*) FROM bot_skill_review_results")==0
    assert count("SELECT COUNT(*) FROM bot_skill_review_budget")==0
    assert count("SELECT COUNT(*) FROM bot_skill_review_activations")==0
    assert "OUTSIDE_SKILL_QA_964" not in text(rows)
    assert "QA EXPLICIT FIX C" in text(history())
    state={"history":history(),"candidate":list(row)}
    if phase=="explicit_pending":
        pathlib.Path("skill-history-before.json").write_text(json.dumps(state,sort_keys=True),encoding="utf-8")
    else:
        before=json.loads(pathlib.Path("skill-history-before.json").read_text(encoding="utf-8"))
        assert state==before,"restart changed synthetic history/review evidence"
    print("INSTALLED_EXPLICIT_REVIEW_BLOCK_PASS",phase,"one explicit correction, one durable local pending candidate, no reviewer call/cost/activation")
elif phase=="manual":
    # Synthetic fixture parameter: same existing history, Ask mode explicit test setting.
    set_("bot.learns","ask");db.commit()
elif phase=="ask_wait":
    assert active()==0
    assert count("SELECT COUNT(*) FROM bot_lessons WHERE bot=0 AND state=0")==1
    assert len(logs())==9
    assert "from now on?" in text(history()).lower(),history()
    print("PASS explicit Ask awaiting user approval")
elif phase=="ask_approved":
    assert active()==1
    row=db.execute("SELECT v.* FROM bot_skill_versions v JOIN bot_skills s ON s.id=v.skill WHERE s.bot=0 AND s.active=v.version").fetchone()
    body=json.loads(row["body"])
    assert body["steps"]==["Use short lines instead","Use plain words, never rhymes"],body
    assert row["approved"]==1 and row["version"]==1
    assert len(logs())==9,"approval unexpectedly transmitted a second learning request"
    assert "OUTSIDE_SKILL_QA_964" not in text(logs())
    print("INSTALLED_MANUAL_APPROVAL_PASS exact explicit typed steps, one version, no background model rewrite")
elif phase in ("canonical_initial","disk_edit","disk_verify","sensitive_edit","sensitive_verify","restore_approved","canonical_restart","canonical_final"):
    row=db.execute("SELECT s.id,s.active,v.body FROM bot_skills s JOIN bot_skill_versions v ON v.skill=s.id AND v.version=s.active WHERE s.bot=0").fetchone()
    assert row
    ident,active_version=row["id"],row["active"]
    path=root/"bots"/"0"/"skills"/f"vestra-managed-{ident}"/"SKILL.md"
    assert path.is_file(),"real approved canonical SKILL.md missing"
    raw=path.read_bytes()
    def sha(b): return hashlib.sha256(b).hexdigest()
    def head(): return db.execute("SELECT current_digest FROM bot_skill_file_heads WHERE bot=0 AND skill=?",(ident,)).fetchone()[0]
    def snapshot(v): return db.execute("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=? AND version=?",(ident,v)).fetchone()
    def versions(): return db.execute("SELECT COUNT(*) FROM bot_skill_versions WHERE skill=?",(ident,)).fetchone()[0]
    state=pathlib.Path("skill-canonical-evidence.json")
    if phase=="canonical_initial":
        assert active_version==1 and versions()==1 and head()==sha(raw)
        assert b"Use plain words, never rhymes" in raw
        assert snapshot(1)["raw"].encode("utf-8")==raw and snapshot(1)["digest"]==sha(raw)
        state.write_text(json.dumps({"id":ident,"first":raw.decode(),"first_sha":sha(raw)}),encoding="utf-8")
        print("PASS actual manual approval canonical raw",sha(raw))
    else:
        evidence=json.loads(state.read_text(encoding="utf-8"))
        assert evidence["id"]==ident
        first=evidence["first"].encode("utf-8")
        assert snapshot(1)["raw"].encode("utf-8")==first and snapshot(1)["digest"]==evidence["first_sha"]
        if phase=="disk_edit":
            assert active_version==1 and raw==first
            edit=raw.replace(b"Use plain words, never rhymes",b"Keep the synthetic risk marker QA_LOCAL_EDIT_814")
            assert edit!=raw
            path.write_bytes(edit)
            evidence.update({"second":edit.decode(),"second_sha":sha(edit)})
            state.write_text(json.dumps(evidence),encoding="utf-8")
        elif phase in ("disk_verify","canonical_restart","canonical_final"):
            second=evidence["second"].encode("utf-8")
            assert active_version==2 and versions()==2 and raw==second and head()==evidence["second_sha"]
            assert snapshot(2)["raw"].encode("utf-8")==second and snapshot(2)["digest"]==evidence["second_sha"]
            if phase!="canonical_restart":
                assert "QA_LOCAL_EDIT_814" in text(logs()[-1]["messages"]),"actual model did not receive local approved edit"
            print("PASS",phase,"exact original and edited history snapshots, active version2")
        elif phase=="sensitive_edit":
            assert active_version==2 and head()==sha(raw)
            unknown=raw.replace(b"permissions: []",b"permissions: [send]").replace(b"QA_LOCAL_EDIT_814",b"QA_UNAPPROVED_PERMISSION_529")
            assert unknown!=raw
            path.write_bytes(unknown)
            evidence["unknown_sha"]=sha(unknown)
            state.write_text(json.dumps(evidence),encoding="utf-8")
        elif phase=="sensitive_verify":
            assert active_version==2 and versions()==2 and sha(raw)==evidence["unknown_sha"] and head()==evidence["second_sha"]
            assert "QA_LOCAL_EDIT_814" in text(logs()[-1]["messages"])
            assert "QA_UNAPPROVED_PERMISSION_529" not in text(logs()[-1]["messages"])
            print("PASS sensitive local edit left exact unknown bytes untouched, old approved version used; no extra version")
        elif phase=="restore_approved":
            path.write_bytes(evidence["second"].encode("utf-8"))
elif phase.startswith("permission_"):
    def sha(b):return hashlib.sha256(b).hexdigest()
    row=db.execute("SELECT s.id,s.active,v.body FROM bot_skills s JOIN bot_skill_versions v ON v.skill=s.id AND v.version=s.active WHERE s.bot=0").fetchone()
    ident,version=row["id"],row["active"]
    path=root/"bots"/"0"/"skills"/f"vestra-managed-{ident}"/"SKILL.md"
    old=db.execute("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=? AND version=2",(ident,)).fetchone()
    oldraw=old["raw"].encode("utf-8")
    assert sha(oldraw)==old["digest"]
    state=pathlib.Path("skill-permission-evidence.json")
    expected=lambda name:oldraw.replace(b"permissions: []",("permissions: ["+name+"]").encode())
    def candidate(name):
        return db.execute("SELECT * FROM bot_skill_permission_candidates WHERE bot=0 AND skill=? AND permission=? ORDER BY id DESC LIMIT 1",(ident,name)).fetchone()
    if phase=="permission_before":
        assert version==2 and path.read_bytes()==oldraw
        state.write_text(json.dumps({"skill":ident,"original_sha":sha(oldraw),"tasks":count("SELECT COUNT(*) FROM tasks")}),encoding="utf-8")
        print("PASS approved exact ordinary raw before sensitive review")
    else:
        evidence=json.loads(state.read_text(encoding="utf-8"))
        assert evidence["skill"]==ident
        assert count("SELECT COUNT(*) FROM tasks")==evidence["tasks"],"skill declaration must not create tasks"
        if phase in ("permission_pending_delete","permission_rejected"):
            c=candidate("delete");assert c and c["raw"].encode()==expected("delete") and c["digest"]==sha(expected("delete"))
            assert c["state"]==("pending" if phase.endswith("delete") else "rejected")
            assert version==2 and path.read_bytes()==oldraw
            assert count("SELECT COUNT(*) FROM bot_skill_permission_versions")==0
        elif phase=="permission_pending_send":
            c=candidate("send");assert c and c["state"]=="pending" and c["raw"].encode()==expected("send") and c["digest"]==sha(expected("send"))
            assert version==2 and path.read_bytes()==oldraw and count("SELECT COUNT(*) FROM bot_skill_permission_versions")==0
            assert candidate("delete")["state"]=="rejected"
        elif phase in ("permission_accepted","permission_host_gate","permission_restart"):
            c=candidate("send");assert c and c["state"]=="consumed" and c["raw"].encode()==expected("send")
            receipt=db.execute("SELECT * FROM bot_skill_permission_versions WHERE skill=? AND version=3",(ident,)).fetchone()
            assert receipt and receipt["candidate"]==c["id"] and receipt["digest"]==sha(expected("send")) and receipt["permission"]=="send"
            assert version==3 and path.read_bytes()==expected("send")
            assert db.execute("SELECT current_digest FROM bot_skill_file_heads WHERE skill=?",(ident,)).fetchone()[0]==sha(expected("send"))
            assert db.execute("SELECT COUNT(*) FROM bot_skill_versions WHERE skill=?",(ident,)).fetchone()[0]==3
            assert candidate("delete")["state"]=="rejected"
            bodies=db.execute("SELECT body FROM bot_skill_versions WHERE skill=? AND version IN(2,3) ORDER BY version",(ident,)).fetchall()
            assert bodies[0][0]==bodies[1][0],"only exact permission metadata changed"
            if phase=="permission_host_gate":
                assert any("does not grant permission" in json.dumps(m["messages"]) for m in logs() if m.get("case")=="Write a poem about clouds after permission declaration"),"host prompt gate missing"
            evidence["accepted_sha"]=sha(expected("send"));evidence["receipt"]=c["id"];state.write_text(json.dumps(evidence),encoding="utf-8")
        else: raise AssertionError(phase)
        print("PASS installed actual sensitive declaration",phase,"exact owner/version/digest, no unauthorized task")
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
    assert len(rows)==16, f'expected 15 lifecycle calls plus one explicit host-gate call: {len(rows)}'
    assert sum(m["case"]=="Write a poem about clouds after permission declaration" for m in rows)==1
    print("INSTALLED_BOT_IDENTITY_ISOLATION_PASS old",expected["owner"],"new",row[0],"old files byte-identical; no old marker in new provider payload")
else: raise AssertionError(phase)
