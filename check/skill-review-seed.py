"""Throwaway Windows runner workspace only; no production provider configuration."""
import sqlite3,json,pathlib,time,sys
db=pathlib.Path(sys.argv[1]);phase=sys.argv[2];assert db.is_file()
con=sqlite3.connect(db,timeout=20)
def put(k,v):con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Synthetic QA","provider.model":"author","provider.url":"http://127.0.0.1:11434","bot.learns":"auto","bot.hands":"off"}.items():put(k,v)
 con.execute("DELETE FROM settings WHERE key='native.chats'")
 con.commit()
 print("SEEDED_SYNTHETIC_AUTHOR_ONLY");sys.exit(0)
assert con.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
rows=con.execute("SELECT id,bot,state FROM bot_skill_review_candidates").fetchall()
assert len(rows)==1 and rows[0][1:]==(0,"pending"),rows
assert con.execute("SELECT count(*) FROM bot_skill_review_evidence").fetchone()[0]==3
for table in ["bot_skill_review_results","bot_skill_review_budget","bot_skill_reviewer_config","bot_skills","bot_skill_versions"]:
 assert con.execute(f"SELECT count(*) FROM {table}").fetchone()[0]==0,table
raw=con.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
assert raw is not None
history=json.loads(raw[0]);chat=next(c for c in history["chats"] if c["id"]==history["current"])
expected=["Summarize vendor meeting","always use exactly 3 bullets","Summarize planning meeting","always write exactly 3 bullets","Summarize project meeting","from now on use exactly 3 bullets"]
assert [text for mine,text in chat["turns"] if mine]==expected,chat["turns"]
answers=[text for mine,text in chat["turns"] if not mine]
old="- First source item\n- Second source item"
fixed=old+"\n- Third source item"
assert answers==[old,fixed]*3,answers
log=pathlib.Path("model.txt").read_text().splitlines()
assert log==["author-request","author-correction"]*3,log
print("PASS candidate pending, three source references, no review config/provider call/active skill, original history persisted",rows)
