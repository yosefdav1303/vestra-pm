"""Independent synthetic routine retry UAT assertions."""
import sqlite3,json,sys
db=sqlite3.connect(sys.argv[1],timeout=20)
phase=sys.argv[2]; prompt=sys.argv[3] if len(sys.argv)>3 else ""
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
elif phase in ("first","second","third"):
    assert len(jobs)==1 and len(reports)==0,(jobs,reports,turns[-8:])
    matches=[i for i,(mine,w) in enumerate(turns) if mine and w.casefold()==prompt.casefold()]
    assert len(matches)==1,(prompt,turns[-12:])
    i=matches[0]; assert i+1<len(turns) and not turns[i+1][0],turns[-12:]
    reply=turns[i+1][1]
    if phase=="first": assert "sedang berjalan" in reply.casefold() and "hasilnya" in reply.casefold(),reply
    else: assert reply=="Rutinitas ini sedang berjalan.",reply
elif phase=="done":
    assert len(jobs)==len(reports)==1,(jobs,reports,turns[-12:])
else: raise AssertionError(phase)
print("PASS exact installed retry",phase,"jobs",len(jobs),"reports",len(reports),"tail",turns[-4:])
db.close()
