import json,sqlite3,sys,time,collections
dbpath,phase,*args=sys.argv[1:]
action=args[0] if args else ""
state=args[1] if len(args)>1 else ""
db=sqlite3.connect(dbpath,timeout=2);db.execute("PRAGMA busy_timeout=2000")
if phase=="seed":
  for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","native.chats":json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic browser QA","folder":"","turns":[[True,"Synthetic local browser test"],[False,"No model call."]]}],"archived":[],"current":1})}.items():db.execute("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)",(k,v))
  db.execute("INSERT INTO bots(id,name,instructions) VALUES(42,'Synthetic control bot','')")
  db.execute("UPDATE bot_identity_watermark SET high=MAX(high,42) WHERE singleton=1")
  db.commit()
  assert db.execute("SELECT COUNT(*) FROM bot_control_permissions").fetchone()[0]==0
  assert db.execute("SELECT COUNT(*) FROM bot_control_audit").fetchone()[0]==0
  sys.exit(0)
rows=db.execute("SELECT id,bot,chat,action,target,state,reason FROM bot_control_audit ORDER BY id").fetchall()
last=next((r for r in reversed(rows) if r[3]==action),None)
if phase=="wait":sys.exit(0 if last and last[5]==state else 1)
if action:assert last and last[5]==state,(phase,last,state)
perms=db.execute("SELECT bot,enabled,revision FROM bot_control_permissions ORDER BY bot").fetchall()
if phase=="opt-in":assert perms==[(0,1,1)] and not rows
if phase=="finish":
  counts=collections.Counter((r[3],r[5]) for r in rows)
  expected={("browser_open","rejected"):1,("browser_open","completed"):5,("browser_open","interrupted"):1,("browser_read","completed"):1,("browser_read","denied"):1,("browser_read","stopped"):1,("browser_fill","completed"):1,("browser_fill","disabled"):1,("browser_click","completed"):1,("browser_navigate","completed"):1,("browser_navigate","stopped"):1,("stop","stopped"):2}
  assert counts==expected,(counts,expected)
  assert perms==[(0,1,3)]
  assert all(r[1]==0 and r[2] in (0,1) and r[4] in ("app","field","window","workspace") for r in rows)
  assert not any(r[5] in ("waiting","claimed") for r in rows)
  raw=" ".join(str(r) for r in db.execute("SELECT * FROM bot_control_audit").fetchall())
  assert all(x not in raw for x in ("http://","QA synthetic browser text","vestra-browser-lab-","/lab/"))
  turns=json.loads(db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])["chats"][0]["turns"]
  assert turns==[[True,"Synthetic local browser test"],[False,"No model call."]]
record={"phase":phase,"at":time.time(),"last":last,"permissions":perms,"audit":rows}
print(json.dumps(record))
with open("browser-lab-proof.jsonl","a",encoding="utf8") as f:f.write(json.dumps(record)+"\n")
