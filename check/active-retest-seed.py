"""Synthetic historical fixture without reviewer authorization (not a real activation).
Native tests exercise actual reviewed activation and independent fake-provider retest."""
import sqlite3,json,pathlib,time,sys,hashlib
db=pathlib.Path(sys.argv[1]);phase=sys.argv[2];assert db.is_file()
con=sqlite3.connect(db,timeout=20)
root=db.parent.parent
skill=71
path=root/"bots"/"0"/"skills"/f"vestra-managed-{skill}"/"SKILL.md"
body={"name":"Synthetic independent formatting","purpose":"Synthetic QA formatting fixture","triggers":["Summarize vendor meeting"],"steps":["Always use exactly 3 bullets"],"limits":[],"stops":[]}
encoded=json.dumps(body,separators=(",",":"),ensure_ascii=False)
raw='---\nname: "Synthetic independent formatting"\ndescription: "Synthetic QA formatting fixture"\nversion: 1\npermissions: []\n---\n\n## Applies when\n- Summarize vendor meeting\n\n## Steps\n- Always use exactly 3 bullets\n'
digest=lambda value: hashlib.sha256(value.encode()).hexdigest()
def put(k,v):con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","bot.learns":"auto","bot.hands":"off"}.items():put(k,v)
 con.execute("DELETE FROM settings WHERE key LIKE 'provider.%' OR key='native.chats'")
 con.execute("INSERT INTO bot_skills(id,bot,project,active,paused,next) VALUES(?,0,NULL,1,0,2)",(skill,))
 con.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,1,?, ?,1,NULL,unixepoch())",(skill,encoded,json.dumps({"chat":None,"turn":None,"manual":False})))
 con.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?,0,?)",(skill,digest(raw)))
 con.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?,1,?,?)",(skill,raw,digest(raw)))
 con.execute("INSERT INTO bot_skill_review_activations(candidate,bot,skill,version,body_digest,proof_digest,at) VALUES(71,0,?,1,?,?,unixepoch())",(skill,digest(encoded),digest("fixture historical receipt stub")))
 path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(raw.encode())
 con.commit();print("SEEDED_SYNTHETIC_HISTORICAL_RECEIPT_STUB_NO_AUTHORIZATION");sys.exit(0)
assert con.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
assert con.execute("SELECT bot,active,paused FROM bot_skills WHERE id=?",(skill,)).fetchone()==(0,1,0)
assert con.execute("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=? AND version=1",(skill,)).fetchone()==(raw,digest(raw))
assert path.read_bytes()==raw.encode()
for table in ["bot_skill_reviewer_config","bot_skill_review_budget","bot_skill_active_retests","bot_skill_review_results","bot_skill_rollback_pending"]:
 assert con.execute(f"SELECT count(*) FROM {table}").fetchone()[0]==0,table
assert con.execute("SELECT count(*) FROM bot_skill_review_activations WHERE skill=?",(skill,)).fetchone()[0]==1
print("PASS no active retest attempt or budget charge, canonical version/receipt unchanged",skill,digest(raw))
