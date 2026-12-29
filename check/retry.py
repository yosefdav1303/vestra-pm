"""Independent synthetic installed routine card retry assertions."""
import sqlite3,json,sys,pathlib
db=sqlite3.connect(sys.argv[1],timeout=20)
phase=sys.argv[2]
data=json.loads(db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])
chat=next(c for c in data["chats"] if c["id"]==data["current"])
turns=chat["turns"]
jobs=db.execute("SELECT id FROM bot_jobs WHERE bot=0").fetchall()
reports=db.execute("SELECT id FROM bot_runs WHERE bot=0").fetchall()
assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="pending":
    assert len(jobs)==0 and len(reports)==0,(jobs,reports)
    assert any(o.get("pending") and o.get("job") and o["turn"]==len(turns)-1 for o in chat.get("outcomes",[])),turns[-4:]
elif phase=="scheduled":
    assert len(jobs)==1 and len(reports)==0,(jobs,reports,turns[-4:])
    pathlib.Path("retry-chat.json").write_text(json.dumps(turns),encoding="utf-8")
elif phase in ("first","second","third"):
    assert len(jobs)==1 and len(reports)==0,(jobs,reports,turns[-8:])
    assert turns==json.loads(pathlib.Path("retry-chat.json").read_text(encoding="utf-8")),turns
elif phase=="done":
    assert len(jobs)==len(reports)==1,(jobs,reports,turns[-12:])
    assert turns==json.loads(pathlib.Path("retry-chat.json").read_text(encoding="utf-8")),turns
else: raise AssertionError(phase)
print("PASS exact installed routine card retry",phase,"jobs",len(jobs),"reports",len(reports),"turns",len(turns))
db.close()
