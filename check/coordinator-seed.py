"""All rows belong to throwaway CI synthetic workspace."""
import sqlite3,json,pathlib,time,sys
db=pathlib.Path(sys.argv[1]);phase=sys.argv[2];assert db.is_file()
con=sqlite3.connect(db,timeout=20)
def put(k,v):con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def get(k):
 row=con.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone();assert row,k;return json.loads(row[0])
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"auto"}.items():put(k,v)
 assert not con.execute("SELECT 1 FROM bots WHERE id IN (77,78)").fetchone()
 con.execute("INSERT INTO bots(id,name,instructions) VALUES(77,'QA Alpha','Synthetic helper A'),(78,'QA Beta','Synthetic helper B')")
 put("native.chats",json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic QA","folder":"","turns":[[True,"Synthetic source only"],[False,"Ready for test."]]}],"archived":[],"current":1}))
 con.commit()
 print("QA synthetic workspace seeded");sys.exit(0)
assert con.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
state=get("native.chats");chat=next(c for c in state["chats"] if c["id"]==state["current"])
q=get("native.chat.queue");items=q["messages"]
assert len(items)==1 and items[0]["chat"]==state["current"] and items[0]["prompt"]=="Queued synthetic follow up",q
assert not any("Queued synthetic follow up" in msg for _,msg in chat["turns"]),chat["turns"]
assert not con.execute("SELECT 1 FROM tasks WHERE title LIKE '%synthetic%'").fetchone()
log=pathlib.Path("model.txt").read_text().splitlines()
assert log.count("coordinator")==1 and log.count("helper-QA Alpha")==1 and log.count("helper-QA Beta")==1 and log.count("combining")==1 and "UNEXPECTED_PROVIDER_CALL" not in log,log
if phase=="waiting":
 assert items[0]["state"]=="Waiting",q
else:
 assert items[0]["state"]=="Paused",q
 text=chat["turns"][-1][1];assert chat["turns"][-1][0] is False
 assert "Vestra could not write one answer" in text and all(x in text for x in ["Alpha completed: synthetic evidence A.","Beta completed: synthetic evidence B."]),text
 helped=chat["helped"];assert len(helped)==2 and all(x["state"]=="Done" for x in helped),helped
 assert log.count("released-loop")==1,log
print("PASS",phase,"queue",items[0]["state"],"calls",log)
