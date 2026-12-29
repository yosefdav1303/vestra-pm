"""Assertions for an isolated synthetic installed Windows workspace."""
import json,pathlib,sqlite3,sys,time
dbpath=pathlib.Path(sys.argv[1]); phase=sys.argv[2]
assert dbpath.is_file(),dbpath
db=sqlite3.connect(dbpath,timeout=20);db.row_factory=sqlite3.Row
def raw(key):
    row=db.execute("SELECT value FROM settings WHERE key=?",(key,)).fetchone()
    return row[0] if row else None
def put(k,v):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def rows(table):
    return [dict(r) for r in db.execute("SELECT * FROM "+table+" ORDER BY id")]
def snapshot():
    return {k:rows(k) for k in ("tasks","notes","projects","bot_jobs")}
def current():
    data=json.loads(raw("native.chats"))
    chat=next(c for c in data["chats"] if c["id"]==data["current"])
    assert chat["turns"][:2]==[[True,"Synthetic installed action guard fixture"],[False,"Synthetic fixture ready"]],chat["turns"]
    return chat
def deeds(title):
    return [d for d in current().get("deeds",[]) if d["title"]==title]
def queue():
    v=raw("native.chat.queue")
    return json.loads(v)["messages"] if v else []
def log(row):
    with open("action-db-evidence.jsonl","a",encoding="utf-8") as f:f.write(json.dumps(row)+"\n")
def before_title(title):
    got=deeds(title)
    assert len(got)==1 and got[0]["state"]=="Waiting" and "Proposed" in got[0]["kind"],got
    return got[0]
def approved(title):
    got=deeds(title)
    assert len(got)==2 and got[0]["state"]=="Kept" and "Proposed" in got[0]["kind"] and got[1]["state"]=="Done" and "Task" in got[1]["kind"],got
    assert got[0].get("note"),got
def exact_db(expected):
    now=snapshot()
    base=json.loads(pathlib.Path("action-baseline.json").read_text(encoding="utf-8"))
    for table in ("notes","projects","bot_jobs"):
        assert now[table]==base[table],(table,now[table],base[table])
    initial=base["tasks"]
    new=[r for r in now["tasks"] if r["id"] not in {t["id"] for t in initial}]
    existing=[r for r in now["tasks"] if r["id"] in {t["id"] for t in initial}]
    assert existing==initial,(existing,initial)
    expected_titles=["UAT exact approval task"] if expected else []
    assert [r["title"] for r in new]==expected_titles,(new,expected_titles)
    if expected:
        assert new[0]["priority"]=="high" and new[0]["description"]=="synthetic approved details",new
    return now
def logs():
    p=pathlib.Path("action-provider.jsonl")
    return [json.loads(line) for line in p.read_text(encoding="utf-8").splitlines()] if p.exists() else []
assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="seed":
    assert raw("action.guard.synthetic") is None,"workspace already seeded"
    config={"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","action.guard.synthetic":"true","bot.hands":"off"}
    for k,v in config.items(): put(k,v)
    put("native.chats",json.dumps({"folders":[],"chats":[{"id":1,"title":"Action guard synthetic UAT","folder":"","turns":[[True,"Synthetic installed action guard fixture"],[False,"Synthetic fixture ready"]]}],"archived":[],"current":1}))
    db.commit()
    pathlib.Path("action-baseline.json").write_text(json.dumps(snapshot(),indent=2),encoding="utf-8")
    print("PASS clean synthetic workspace seeded")
else:
    expected=phase in ("after_approve","approved_restart","queue_waiting","queue_paused","pending_restart","after_cancel","final_restart")
    now=exact_db(expected)
    it=deeds("Staf Finance login aplikasi")
    assert len(it)==1 and "Failed" in it[0]["state"] and it[0]["kind"]=="None",it
    assert [x["case"] for x in logs()].count("IT")==1,logs()
    if phase=="advice":
        assert not queue(),queue()
    elif phase=="before_approve":
        before_title("UAT exact approval task")
    else:
        approved("UAT exact approval task")
    if phase=="queue_waiting":
        assert [(q["prompt"],q["state"]) for q in queue()]==[("iya","Waiting")],queue()
    if phase in ("queue_paused","pending_restart"):
        before_title("UAT canceled task")
        assert [(q["prompt"],q["state"]) for q in queue()]==[("iya","Paused")],queue()
    if phase in ("after_cancel","final_restart"):
        got=deeds("UAT canceled task")
        assert len(got)==1 and got[0]["state"]=="Kept" and "Proposed" in got[0]["kind"] and got[0].get("note"),got
        assert [(q["prompt"],q["state"]) for q in queue()]==[("iya","Paused")],queue()
    assert not any(x["case"]=="QUEUED_YES" for x in logs()),logs()
    log({"phase":phase,"workspace":now,"deeds":current().get("deeds",[]),"queue":queue(),"provider_cases":[x["case"] for x in logs()]})
    print("PASS",phase,"task titles",[x["title"] for x in now["tasks"]],"queue",[x["state"] for x in queue()])
db.close()
