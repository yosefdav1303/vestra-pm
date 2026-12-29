"""Assertions for the synthetic installed-Windows upgrade fixture; never use on user data."""
import hashlib, json, pathlib, shutil, sqlite3, sys, time, zipfile, struct, zlib
db_path = pathlib.Path(sys.argv[1])
phase = sys.argv[2]
assert db_path.is_file(), db_path
root = db_path.parent.parent
db = sqlite3.connect(db_path, timeout=20)
db.row_factory = sqlite3.Row
now = int(time.time())
asset_rel = "files/upgrade-stock.xlsx"
asset_path = root / asset_rel
image_rel = "files/upgrade-note-image.png"
image_path = root / image_rel
other_key = "native.chats.bot.77"
main_turns = [[True,"berapa stok semen di toko?"],[False,"Stok semen tinggal **42 sak**. Itu cukup untuk sekitar lima hari."],[True,"kalau pasir?"],[False,"Pasir masih 6 kubik, aman sampai akhir bulan."]]
other_turns = [[True,"SYNTHETIC SECOND BOT QUESTION"],[False,"SYNTHETIC SECOND BOT ANSWER"]]
def put(key, value):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(key,value,now))
def get(key):
    row=db.execute("SELECT value FROM settings WHERE key=?",(key,)).fetchone()
    assert row, key
    return json.loads(row[0])
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def chat(key, chat_id):
    data=get(key)
    assert data.get("current")==chat_id, (key,data.get("current"))
    matches=[c for c in data["chats"] if c["id"]==chat_id]
    assert len(matches)==1 and len(data["chats"])==2,(key,data)
    return matches[0]
def assets():
    return [dict(r) for r in db.execute("SELECT id,name,relative_path,mime_type,size_bytes,folder,external_path FROM file_assets WHERE name='upgrade-stock.xlsx'")]
def note_and_canvas():
    note=[dict(r) for r in db.execute("SELECT id,title,folder,tags,body,updated_at FROM notes WHERE title='UAT Legacy Notes'")]
    canvas=[dict(r) for r in db.execute("SELECT id,kind,x,y,w,h,text,color,from_id,to_id,canvas_id FROM canvas_items WHERE text LIKE 'rect\nUAT legacy%' OR text LIKE 'diamond\nUAT legacy%' OR text='→UAT legacy link' ORDER BY id")]
    image=[dict(r) for r in db.execute("SELECT id,name,relative_path,mime_type,size_bytes,folder,external_path FROM file_assets WHERE name='upgrade-note-image.png'")]
    return {"note":note,"canvas":canvas,"image":image,"image_sha":sha(image_path)}
def botrows():
    return [list(r) for r in db.execute("SELECT id,name,instructions FROM bots WHERE id IN (0,77) ORDER BY id")]
def assert_integrity():
    assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
def seed():
    assert not db.execute("SELECT 1 FROM settings WHERE key=?",("upgrade.synthetic",)).fetchone(), "already seeded"
    assert not db.execute("SELECT 1 FROM bots WHERE id=77").fetchone(), "not a clean fixture"
    for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"id","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","upgrade.synthetic":"true"}.items(): put(k,v)
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(77,'Upgrade QA Bot','Synthetic second bot only')")
    asset_path.parent.mkdir(parents=True,exist_ok=True)
    entries={
    "[Content_Types].xml":'<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',
    "_rels/.rels":'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>',
    "xl/workbook.xml":'<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Stock" sheetId="1" r:id="rId1"/></sheets></workbook>',
    "xl/_rels/workbook.xml.rels":'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
    "xl/worksheets/sheet1.xml":'<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Synthetic stock</t></is></c><c r="B1"><v>42</v></c></row></sheetData></worksheet>'}
    with zipfile.ZipFile(asset_path,"w",zipfile.ZIP_DEFLATED) as z:
        for name,content in entries.items(): z.writestr(name,content)
    db.execute("INSERT INTO file_assets(name,relative_path,mime_type,size_bytes,folder,preview_status,index_status,availability,created_at,updated_at) VALUES(?,?,?,?,?,'unsupported','queued','available',?,?)",("upgrade-stock.xlsx",asset_rel,"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",asset_path.stat().st_size,"Files",now,now))
    # Simple generated raster fixture; no external images or personal files.
    def chunk(tag,data):
        return struct.pack(">I",len(data))+tag+data+struct.pack(">I",zlib.crc32(tag+data)&0xffffffff)
    w,h=420,260
    rows=b"".join(b"\x00"+bytes([40+y%160,90,180])*(w//2)+bytes([220,120,y%220])*(w-w//2) for y in range(h))
    image_path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(rows))+chunk(b"IEND",b""))
    image_id=db.execute("INSERT INTO file_assets(name,relative_path,mime_type,size_bytes,folder,preview_status,index_status,availability,created_at,updated_at) VALUES(?,?,?,?,?,'unsupported','queued','available',?,?)",("upgrade-note-image.png",image_rel,"image/png",image_path.stat().st_size,"Files",now,now)).lastrowid
    note_body="# UAT Legacy Notes\n\n| No. | Requirement |\n| --- | --- |\n| 1 | Preserve original note |\n\n```mermaid\nflowchart TD\n  a[\"Legacy start\"] --> b[\"Legacy end\"]\n```\n\n![UAT synthetic image](vestra-file:"+str(image_id)+")"
    db.execute("INSERT INTO notes(title,folder,body,updated_at) VALUES('UAT Legacy Notes','Inbox',?,?)",(note_body,now))
    canvas=db.execute("SELECT id FROM canvases ORDER BY id LIMIT 1").fetchone()
    canvas_id=canvas[0] if canvas else db.execute("INSERT INTO canvases(name,created_at) VALUES('UAT legacy board',?)",(now,)).lastrowid
    left=db.execute("INSERT INTO canvas_items(kind,x,y,w,h,text,color,updated_at,canvas_id) VALUES('shape',80,80,170,90,'rect\nUAT legacy start','blue',?,?)",(now,canvas_id)).lastrowid
    right=db.execute("INSERT INTO canvas_items(kind,x,y,w,h,text,color,updated_at,canvas_id) VALUES('shape',320,80,170,90,'diamond\nUAT legacy end','green',?,?)",(now,canvas_id)).lastrowid
    db.execute("INSERT INTO canvas_items(kind,x,y,w,h,text,color,from_id,to_id,updated_at,canvas_id) VALUES('connector',0,0,0,0,'→UAT legacy link','slate',?,?,?,?)",(left,right,now,canvas_id))
    ref={"name":"upgrade-stock.xlsx","path":str(asset_path)}
    def record(i,title,turns,attachment):
        return json.dumps({"folders":["QA Folder"],"chats":[{"id":i+1,"title":"QA older active","folder":"QA Folder","turns":[[True,"OLDER ACTIVE "+str(i)],[False,"OLDER ACTIVE ANSWER "+str(i)]]},{"id":i,"title":title,"folder":"","turns":turns,"attachments":[ref] if attachment else []}],"archived":[{"id":i+7,"title":"QA archive","folder":"QA Folder","turns":[[True,"ARCHIVE "+str(i)],[False,"ARCHIVE ANSWER "+str(i)]],"qa_metadata":{"preserve":True}}],"current":i})
    put("native.chats",record(1,"Stok toko",main_turns,True))
    put(other_key,record(19,"Second bot chat",other_turns,False))
    db.execute("INSERT INTO tasks(title,status,priority,created_at,updated_at) VALUES('Telepon pemasok','todo','high',?,?)",(now,now))
    db.commit()
    print("PASS seed: two synthetic bot histories and managed spreadsheet",assets())
def baseline():
    assert_integrity()
    assert chat("native.chats",1)["turns"]==main_turns
    assert chat(other_key,19)["turns"]==other_turns
    assert len(assets())==1
    assert asset_path.is_file()
    snapshot={"raw_main":db.execute("SELECT value FROM settings WHERE key=?",("native.chats",)).fetchone()[0],"raw_other":db.execute("SELECT value FROM settings WHERE key=?",(other_key,)).fetchone()[0],"bots":botrows(),"main":chat("native.chats",1),"other":chat(other_key,19),"main_data":get("native.chats"),"other_data":get(other_key),"assets":assets(),"file_sha":sha(asset_path),"note_canvas":note_and_canvas()}
    assert snapshot["main"]["attachments"]==[{"name":"upgrade-stock.xlsx","path":str(asset_path)}]
    assert len(snapshot["note_canvas"]["note"])==1 and len(snapshot["note_canvas"]["canvas"])==3 and len(snapshot["note_canvas"]["image"])==1
    pathlib.Path("baseline.json").write_text(json.dumps(snapshot,indent=2),encoding="utf-8")
    backup=pathlib.Path("upgrade-backup")
    assert not backup.exists()
    shutil.copytree(root,backup)
    assert sha(backup/asset_rel)==snapshot["file_sha"]
    assert sha(backup/image_rel)==snapshot["note_canvas"]["image_sha"]
    with sqlite3.connect(backup/".vestra/workspace.db") as copy:
        assert copy.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
        assert json.loads(copy.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])["current"]==1
    print("PASS before: v0.11.0 reopened fixture, backup verified",snapshot["file_sha"])

def raw(key):
    row=db.execute("SELECT value FROM settings WHERE key=?",(key,)).fetchone()
    return row[0] if row else None
def timeline(key, prior, raw_before, required=True):
    current=get(key)
    if len(current["chats"])==2 and not required:
        assert raw(key)==raw_before, (key,"unopened other bot changed")
        return None
    expected_id=max(c["id"] for c in prior["chats"]+prior["archived"])+1
    assert current["current"]==expected_id and len(current["chats"])==1, (key,current)
    ordered=sorted(prior["chats"],key=lambda c:c["id"])
    expected=[turn for c in ordered for turn in c["turns"]]
    held=current["chats"][0]
    assert held["turns"][:len(expected)]==expected,(key,held["turns"],expected)
    assert current["archived"]==prior["archived"],"archive metadata lost"
    assert current["folders"]==prior["folders"],"folders lost"
    assert held["attachments"]==[a for c in ordered for a in c.get("attachments",[])],(key,held["attachments"])
    suffix=key.removeprefix("native.chats")
    backup="native.chats.before-single-timeline"+suffix
    mapping="native.chats.single-timeline-map"+suffix
    assert raw(backup)==raw_before,(key,"original raw backup differs")
    offset=0; origins={}
    for c in ordered:
        origins[str(c["id"])]={"offset":offset,"count":len(c["turns"])}
        offset+=len(c["turns"])
    assert get(mapping)=={"timeline":expected_id,"origins":origins},(key,get(mapping))
    return held
def check():
    assert_integrity()
    base=json.loads(pathlib.Path("baseline.json").read_text(encoding="utf-8"))
    assert botrows()==base["bots"],botrows()
    assert assets()==base["assets"],assets()
    assert sha(asset_path)==base["file_sha"]
    assert sha(pathlib.Path("upgrade-backup")/asset_rel)==base["file_sha"]
    assert note_and_canvas()==base["note_canvas"],"note/canvas/file data changed"
    if phase=="restored":
        assert raw("native.chats")==base["raw_main"],"original backup chat differs"
        assert raw(other_key)==base["raw_other"],"original backup other bot differs"
        assert db.execute("SELECT count(*) FROM bot_jobs").fetchone()[0]==0
        assert db.execute("SELECT count(*) FROM bot_runs").fetchone()[0]==0
        print("PASS exact backup restored using v0.11.0, original IDs and asset hash")
        return
    first=timeline("native.chats",base["main_data"],base["raw_main"])
    other=timeline(other_key,base["other_data"],base["raw_other"],phase!="after")
    expected=main_turns+[[True,"OLDER ACTIVE 1"],[False,"OLDER ACTIVE ANSWER 1"]]
    if phase in ("after","other","restart"):
        assert first["turns"]==expected,(phase,first["turns"])
        if other: assert other["turns"]==other_turns+[[True,"OLDER ACTIVE 19"],[False,"OLDER ACTIVE ANSWER 19"]]
        print("PASS",phase,"legacy chat timeline",first["id"],"archive metadata, exact backup, attachment and origin map")
    if phase.startswith("queue_"):
        queue=get("native.chat.queue")
        prompts=["jawab singkat uat queue first pelan pelan","jawab singkat uat queue second","jawab singkat uat queue third"]
        replies=["UAT_QUEUE_FIRST_OK","UAT_QUEUE_SECOND_OK","UAT_QUEUE_THIRD_OK"]
        approval_prompt="jawab singkat uat queue approval pelan pelan"
        turns=first["turns"]
        off=next(i for i,(mine,words) in enumerate(turns) if mine and words==prompts[0])
        expected=[turn for prompt,reply in zip(prompts,replies) for turn in [[True,prompt],[False,reply]]]
        messages=queue["messages"]
        cid=first["id"]
        if phase=="queue_wait":
            assert turns[off:]==[[True,prompts[0]]],turns[off:]
            assert [(m["prompt"],m["state"],m["chat"]) for m in messages]==[(prompts[1],"Waiting",cid),(prompts[2],"Waiting",cid)],messages
        elif phase=="queue_drained":
            assert turns[off:]==expected,turns[off:]
            assert messages==[],messages
        elif phase=="queue_approval_wait":
            assert turns[off:]==expected+[[True,approval_prompt]],turns[off:]
            assert [(m["prompt"],m["state"],m["chat"]) for m in messages]==[("iya","Waiting",cid)],messages
        elif phase in ("queue_approval","queue_restart"):
            assert turns[off:]==expected+[[True,approval_prompt],[False,"UAT_APPROVAL Apakah kamu setuju?"]],turns[off:]
            assert [(m["prompt"],m["state"],m["chat"]) for m in messages]==[("iya","Paused",cid)],messages
            if phase=="queue_approval":
                pathlib.Path("paused-queue.json").write_text(json.dumps(queue),encoding="utf-8")
            else:
                assert queue==json.loads(pathlib.Path("paused-queue.json").read_text(encoding="utf-8"))
        else: raise AssertionError(phase)
        print("PASS queue",phase,"timeline",cid,"states",[m["state"] for m in messages])
    if phase.startswith("mode_"):
        mode=phase.removeprefix("mode_")
        assert raw("bot.hands") is None or raw("bot.hands") in ("auto","ask","off")
        if mode=="default": db.execute("DELETE FROM settings WHERE key='bot.hands'")
        else: put("bot.hands",mode)
        db.commit()
        print("MODE", mode,repr(raw("bot.hands")))
if phase=="seed": seed()
elif phase=="before": baseline()
else: check()
db.close()
