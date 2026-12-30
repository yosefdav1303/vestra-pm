import sqlite3,sys,json
db, phase = sys.argv[1:]
c=sqlite3.connect(db); c.execute("PRAGMA busy_timeout=5000")
if phase=="seed":
    for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark"}.items(): c.execute("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)",(k,v))
    c.execute("INSERT INTO bots(id,name,instructions) VALUES(42,'Synthetic control bot','')")
    c.execute("UPDATE bot_identity_watermark SET high=MAX(high,42) WHERE singleton=1")
    c.commit()
rows=c.execute("SELECT bot,enabled,revision FROM bot_control_permissions ORDER BY bot").fetchall()
audit=c.execute("SELECT bot,chat,action,target,digest,state,reason FROM bot_control_audit ORDER BY id").fetchall()
expect={
 "seed":[], "default":[], "bot0-on":[(0,1,1)], "stop":[(0,1,1)], "bot0-off":[(0,0,2)],
 "bot42-on":[(0,0,2),(42,1,1)], "restart":[(0,0,2),(42,1,1)],
 "finish":[(0,0,2),(42,0,2)]
}[phase]
assert rows==expect,(phase,rows,expect)
expected_audit=[] if phase in ("seed","default","bot0-on") else [(0,0,"stop","workspace","","stopped","physical_stop")]
assert audit==expected_audit,(phase,audit,expected_audit)
print(json.dumps({"phase":phase,"permissions":rows,"audit":audit}))
