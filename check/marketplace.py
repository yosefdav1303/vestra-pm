"""Disposable installed marketplace oracle. No user workspace, model or external calls."""
import hashlib,json,pathlib,sqlite3,sys,time
dbp=pathlib.Path(sys.argv[1]); phase=sys.argv[2]
assert dbp.is_file()
root=dbp.parent.parent
db=sqlite3.connect(dbp,timeout=20);db.row_factory=sqlite3.Row
def q(sql,args=()):return db.execute(sql,args).fetchall()
def setting(k,v):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def digest(b):return hashlib.sha256(b).hexdigest()
def hist(k):
    raw=q("SELECT value FROM settings WHERE key=?",(k,))
    return [turn for c in json.loads(raw[0][0]).get("chats",[]) for turn in c.get("turns",[])] if raw else []
expected_turns={
  "native.chats":[[True,"MARKETPLACE synthetic history 0"],[False,"MARKETPLACE prior answer 0"]],
  "native.chats.bot.100":[[True,"MARKETPLACE synthetic history 100"],[False,"MARKETPLACE prior answer 100"]],
}
expected_head="""---
name: "Meeting summary"
description: "Summarize meeting notes without inventing decisions"
version: 1
permissions: []
---

## Applies when
- summarize a meeting
- ringkas rapat

## Steps
- List decisions first and distinguish proposals from confirmed decisions.
- List action items, keeping owner and due date unknown when not stated.
- Separate open questions and missing context.

## Limits
- Use only supplied information. Do not send messages, run commands, delete or change files, or grant tool permissions.

## Stop and ask
- Ask before relying on missing information or any action outside this instruction.
"""
def check_file(row,edited):
    skill,bot,project,active,paused=row["id"],row["bot"],row["project"],row["active"],row["paused"]
    assert project is None and active==(2 if edited else 1) and not paused,dict(row)
    expected=expected_head.replace("Meeting summary","Edited meeting summary") if edited else expected_head
    p=root/"bots"/str(bot)/"skills"/f"vestra-managed-{skill}"/"SKILL.md"
    raw=p.read_bytes();assert raw.decode("utf8").replace("\r\n","\n")==expected
    assert p.is_file() and p.resolve().is_relative_to(root.resolve())
    head=q("SELECT bot,current_digest FROM bot_skill_file_heads WHERE skill=?",(skill,))
    assert len(head)==1 and list(head[0])==[bot,digest(raw)]
    versions=q("SELECT version,body,origin,approved FROM bot_skill_versions WHERE skill=? ORDER BY version",(skill,))
    assert len(versions)==active
    for i,v in enumerate(versions,1):
        assert v["version"]==i and v["approved"] and json.loads(v["origin"])["manual"]
        approved=q("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=? AND version=?",(skill,i))
        assert len(approved)==1 and approved[0]["digest"]==digest(approved[0]["raw"].encode("utf8"))
        assert approved[0]["raw"].replace("\r\n","\n")== (expected if i==2 else expected_head)
    pathlib.Path(f"marketplace-bot-{bot}-v{active}.md").write_bytes(raw)
    return dict(row)|{"sha256":digest(raw)}
if phase=="seed":
    assert not q("SELECT 1 FROM bot_skills"),"fresh isolated DB must have no skills"
    for k,v in {"marketplace.synthetic":"1","native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.learns":"ask"}.items():setting(k,v)
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(100,'Catalog QA','Synthetic second bot')")
    for key,turns in expected_turns.items():
        setting(key,json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic catalog QA","folder":"","turns":turns}],"archived":[],"current":1}))
    db.commit()
    print("PASS fresh installer synthetic fixture only")
else:
    assert q("SELECT value FROM settings WHERE key='marketplace.synthetic'")[0][0]=="1"
    for key,turns in expected_turns.items():assert hist(key)==turns,(key,hist(key))
    log=pathlib.Path("skill-model.jsonl")
    assert not log.exists() or not log.read_text(encoding="utf8").strip(),"Marketplace must never access model"
    rows=q("SELECT * FROM bot_skills ORDER BY bot,id")
    expected={"before":[], "installed0":[0], "edited0":[0], "installed100":[0,100], "narrow_edited100":[0,100]}[phase]
    assert [r["bot"] for r in rows]==expected,[dict(r) for r in rows]
    assert not q("SELECT 1 FROM bot_skill_file_journal"),"publication still incomplete"
    evidence=[]
    for row in rows:evidence.append(check_file(row,(row["bot"]==0 and phase in ("edited0","installed100","narrow_edited100")) or (row["bot"]==100 and phase=="narrow_edited100")))
    assert len(list(root.glob("bots/*/skills/vestra-managed-*/SKILL.md")))==len(expected)
    with open("marketplace-oracle.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"phase":phase,"skills":evidence,"history":expected_turns,"provider_calls":0})+"\n")
    print("PASS",phase,"exact files",len(rows),"history preserved, provider calls zero")
