import sqlite3,json,sys,time,pathlib
p=pathlib.Path(sys.argv[1]); phase=sys.argv[2]
con=sqlite3.connect(p)
reply="**Treasury** analyst\n\n- Alpha bullet\n\n> Quoted sentence\n\n| Field | Value |\n|---|---|\n| Account | Settlement |"
turns=[[True,"Synthetic QA only"],[False,reply]]
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","native.chats":json.dumps({"folders":[],"chats":[{"id":1,"title":"Synthetic selection QA","folder":"","turns":turns}],"archived":[],"current":1})}.items():
  con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
 con.commit()
else:
 d=json.loads(con.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])
 assert next(c["turns"] for c in d["chats"] if c["id"]==d["current"])==turns, d
 print("PASS stored chat unchanged, no new message sent")
