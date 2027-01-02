import json,sqlite3,sys,time,pathlib,collections
p,phase,*args=sys.argv[1:]
action=args[0] if args else ""
state=args[1] if len(args)>1 else ""
db=sqlite3.connect(p,timeout=2)
db.execute("PRAGMA busy_timeout=2000")
if phase=="seed":
    for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","native.chats":json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic lab QA","folder":"","turns":[[True,"Synthetic local test"],[False,"No model call."]]}],"archived":[],"current":1})}.items():
        db.execute("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)",(k,v))
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(42,'Synthetic control bot','')")
    db.execute("UPDATE bot_identity_watermark SET high=MAX(high,42) WHERE singleton=1")
    db.commit()
    assert db.execute("SELECT COUNT(*) FROM bot_control_permissions").fetchone()[0]==0
    assert db.execute("SELECT COUNT(*) FROM bot_control_audit").fetchone()[0]==0
    print("Synthetic fixture seed complete");sys.exit(0)
rows=db.execute("SELECT id,bot,chat,action,target,state,reason FROM bot_control_audit ORDER BY id").fetchall()
latest=next((r for r in reversed(rows) if r[3]==action),None)
def matched():return latest and ((state=="completed_or_uncertain" and latest[5] in ("completed","uncertain")) or latest[5]==state)
if phase=="wait":sys.exit(0 if matched() else 1)
if action: assert matched(),(phase,latest,state)
perms=db.execute("SELECT bot,enabled,revision FROM bot_control_permissions ORDER BY bot").fetchall()
if phase=="opt-in":assert perms==[(0,1,1)] and not rows
if phase=="finish":
    counts=collections.Counter((r[3],r[5]) for r in rows)
    expected={("open_app","rejected"):1,("open_app","completed"):5,("open_app","interrupted"):1,("open_app","stopped"):1,("click","completed"):1,("click","stopped"):2,("type","completed"):1,("type","disabled"):1,("screenshot","completed"):1,("stop","stopped"):3}
    completed=expected.copy();completed[("click","completed")]=2
    uncertain=expected.copy();uncertain[("click","uncertain")]=1
    assert counts in (completed,uncertain),(counts,completed,uncertain)
    assert perms==[(0,1,3)],perms
    assert all(r[1]==0 and r[2] in (0,1) and r[4] in ("app","field","window","workspace") for r in rows)
    assert not any(r[5] in ("waiting","claimed") for r in rows)
    turns=json.loads(db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])["chats"][0]["turns"]
    assert turns==[[True,"Synthetic local test"],[False,"No model call."]],turns
    raw=" ".join(str(r) for r in db.execute("SELECT * FROM bot_control_audit").fetchall())
    for prohibited in ("QA synthetic text","Vestra synthetic lab [","password: example"):
        assert prohibited not in raw,"raw fixture payload appeared in audit"
record={"phase":phase,"at":time.time(),"last":latest,"permissions":perms,"audit":rows}
print(json.dumps(record))
with open("control-lab-proof.jsonl","a",encoding="utf-8") as f:f.write(json.dumps(record)+"\n")
