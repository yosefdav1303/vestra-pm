"""Disposable v0.11.1 -> RC upgrade and real Settings restore oracle. Synthetic only."""
import hashlib,json,pathlib,sqlite3,sys,zipfile,struct,zlib
root=pathlib.Path(sys.argv[1]);phase=sys.argv[2];port=sys.argv[3] if len(sys.argv)>3 else ""
db=sqlite3.connect(root/'.vestra'/'workspace.db',timeout=10);db.row_factory=sqlite3.Row
KEY='native.chats';OTHER='native.chats.bot.77'
MAIN=[[True,'RC_PRIVATE_OLD_MAIN_1'],[False,'RC_PRIVATE_OLD_MAIN_A'],[True,'RC_PRIVATE_OLD_MAIN_2'],[False,'RC_PRIVATE_OLD_MAIN_B']]
SECOND=[[True,'RC_PRIVATE_OTHER_1'],[False,'RC_PRIVATE_OTHER_A'],[True,'RC_PRIVATE_OTHER_2'],[False,'RC_PRIVATE_OTHER_B']]
ARCH1={'id':8,'title':'RC synthetic archived main','folder':'RC Folder','turns':[[True,'RC_PRIVATE_ARCHIVE_MAIN'],[False,'RC_PRIVATE_ARCHIVE_MAIN_A']],'qa_metadata':{'preserve':True}}
ARCH2={'id':26,'title':'RC synthetic archived secondary','folder':'RC Folder','turns':[[True,'RC_PRIVATE_ARCHIVE_OTHER'],[False,'RC_PRIVATE_ARCHIVE_OTHER_A']],'qa_metadata':{'preserve':True}}
SKILL='bots/0/skills/rc-synthetic-local/SKILL.md'
SKILL_BYTES=b'---\nname: RC synthetic local skill\ndescription: Synthetic local instruction\npermissions: []\n---\nKeep supplied test labels unchanged.\n'
FILE='Files/rc-history.xlsx';IMAGE='Files/rc-note-image.png';VAULT='RC_SYNTHETIC_VAULT_MARKER_0_12_0_NOT_REAL'
PROMPTS=['Tell me one fact about birds','Tell me one fact about fish']
REPLIES=['Birds have feathers. RC synthetic reply one.','Fish have gills. RC synthetic reply two.']
def one(q,args=()):
    row=db.execute(q,args).fetchone();assert row is not None,q;return row[0]
def setting(k):
    row=db.execute('SELECT value FROM settings WHERE key=?',(k,)).fetchone();return row[0] if row else None
def put(k,v):db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v))
def data(k):return json.loads(setting(k))
def hash_(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def rows(q,args=()):return [dict(r) for r in db.execute(q,args)]
def wire():
    p=pathlib.Path('rc-model-wire.jsonl');return [json.loads(l) for l in p.read_text().splitlines()] if p.exists() else []
def error_free():assert not pathlib.Path('rc-model-error.txt').exists(),'Synthetic model request violated current-turn disclosure oracle'
def history_record(ids,turns,archive,attach=False):
    a,b=ids
    return {'current':b,'folders':['RC Folder'],'chats':[{'id':a,'title':'RC synthetic earlier chat','folder':'RC Folder','turns':turns[:2],'attachments':[{'name':'rc-history.xlsx','path':FILE}] if attach else []},{'id':b,'title':'RC synthetic latest chat','folder':'','turns':turns[2:]}],'archived':[archive]}
MANAGED_ID=91
MANAGED='bots/0/skills/vestra-managed-91/SKILL.md'
def managed_body(version):
    return {"name":"Synthetic approved local test","purpose":"Synthetic backup review","triggers":["Summarize vendor meeting"],"steps":[f"Include QA_RC_MANAGED_V{version}"],"limits":["Use only supplied synthetic text"],"stops":[]}
def managed_raw(body,version):
    out=f'---\nname: {json.dumps(body["name"])}\ndescription: {json.dumps(body["purpose"])}\nversion: {version}\npermissions: []\n---\n'
    for heading,key in [("Applies when","triggers"),("Steps","steps"),("Limits","limits"),("Stop and ask","stops")]:
        if body[key]:out+=f"\n## {heading}\n"+"".join(f"- {line}\n" for line in body[key])
    return out
def seed_managed():
    # Same approved synthetic storage schema and canonical rendering as installed #426 backup fixture.
    db.execute("INSERT INTO bot_skills(id,bot,project,active,paused,next) VALUES(?,0,NULL,2,0,3)",(MANAGED_ID,))
    for v in [1,2]:
        b=managed_body(v);text=managed_raw(b,v);digest=hashlib.sha256(text.encode("utf-8")).hexdigest()
        db.execute("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?,?,?,?,1,?,?)",(MANAGED_ID,v,json.dumps(b),json.dumps({"chat":None,"turn":None,"manual":True}),None if v==1 else 1,v))
        db.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?,?,?,?)",(MANAGED_ID,v,text,digest))
        db.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?,?,?,?,?)",(MANAGED_ID,v,None if v==1 else 1,"publish",v))
    db.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?,0,?)",(MANAGED_ID,digest))
    path=root/MANAGED;path.parent.mkdir(parents=True,exist_ok=False);path.write_bytes(text.encode("utf-8"))
def managed_state():
    data=(root/MANAGED).read_bytes();cur=hashlib.sha256(data).hexdigest()
    expected=managed_raw(managed_body(2),2).encode("utf-8")
    assert data==expected
    assert one("SELECT current_digest FROM bot_skill_file_heads WHERE bot=0 AND skill=91")==cur
    assert one("SELECT active FROM bot_skills WHERE bot=0 AND id=91")==2
    assert one("SELECT COUNT(*) FROM bot_skill_versions WHERE skill=91 AND approved=1")==2
    assert one("SELECT digest FROM bot_skill_file_versions WHERE skill=91 AND version=2")==cur
    return {"sha":cur,"head":rows("SELECT * FROM bot_skill_file_heads WHERE bot=0 AND skill=91"),"skill":rows("SELECT * FROM bot_skills WHERE bot=0 AND id=91"),"versions":rows("SELECT * FROM bot_skill_versions WHERE skill=91 ORDER BY version"),"raw_versions":rows("SELECT * FROM bot_skill_file_versions WHERE skill=91 ORDER BY version"),"changelog":rows("SELECT * FROM bot_skill_changelog WHERE skill=91 ORDER BY id")}
def seed():
    assert setting('rc.synthetic') is None
    for k,v in {'native.onboarded':'1','native.bot_intro':'1','native.language':'en','native.theme':'dark','provider.kind':'ollama','provider.name':'RC synthetic model','provider.model':'rc-fake','provider.url':'http://127.0.0.1:'+port,'updates.auto':'true','backup.auto_enabled':'false','notch.hidden':'true','rc.synthetic':'1'}.items():put(k,v)
    db.execute("INSERT INTO bots(id,name,instructions) VALUES(77,'RC synthetic secondary','RC_PRIVATE_BOT_INSTRUCTIONS')")
    archive=zipfile.ZipFile(root/FILE,'w',zipfile.ZIP_DEFLATED)
    for k,v in {"[Content_Types].xml":'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',"_rels/.rels":'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>',"xl/workbook.xml":'<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Stock" sheetId="1" r:id="rId1"/></sheets></workbook>',"xl/_rels/workbook.xml.rels":'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',"xl/worksheets/sheet1.xml":'<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>RC_PRIVATE_FILE_CONTENT</t></is></c><c r="B1"><v>42</v></c></row></sheetData></worksheet>'}.items():archive.writestr(k,v)
    archive.close()
    def chunk(tag,data):return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data)&0xffffffff)
    (root/IMAGE).write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',2,2,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(b'\x00\xff\x00\x00\x00\xff\x00'*2))+chunk(b'IEND',b''))
    for rel,mime in [(FILE,'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'),(IMAGE,'image/png')]:
        db.execute("INSERT INTO file_assets(name,relative_path,mime_type,size_bytes,folder,preview_status,index_status,availability,created_at,updated_at) VALUES(?,?,?,?,?,'unsupported','queued','available',1,1)",(pathlib.Path(rel).name,rel,mime,(root/rel).stat().st_size,'Files'))
    image_id=one('SELECT id FROM file_assets WHERE relative_path=?',(IMAGE,))
    note=db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES('RC synthetic preserved note','Inbox','qa',?,1)",('# RC_PRIVATE_NOTE_CONTENT\n\n| A | B |\n| --- | --- |\n| 1 | 42 |\n\n'+f'![Synthetic note image](vestra-file:{image_id})',)).lastrowid
    db.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES(?,'RC older title','Inbox','qa','RC_PRIVATE_NOTE_VERSION',1)",(note,))
    project=db.execute("INSERT INTO projects(name,description,status,created_at,updated_at) VALUES('RC synthetic preserved project','RC_PRIVATE_PROJECT_DETAIL','active',1,1)").lastrowid
    for title,status,priority in [('RC synthetic preserved task','todo','high'),('RC synthetic completed task','done','medium')]:
        db.execute("INSERT INTO tasks(title,description,status,priority,project_id,created_at,updated_at) VALUES(?,?,?,?,?,1,1)",(title,'RC_PRIVATE_TASK_BODY',status,priority,project))
    put(KEY,json.dumps(history_record((1,2),MAIN,ARCH1,True),separators=(',',':')))
    put(OTHER,json.dumps(history_record((19,20),SECOND,ARCH2),separators=(',',':')))
    skill_path=root/SKILL;skill_path.parent.mkdir(parents=True,exist_ok=True);skill_path.write_bytes(SKILL_BYTES)
    seed_managed()
    db.commit()
    # Exact old source before any app migration, for later recovery proof.
    pathlib.Path('rc-seeded-main.json').write_text(setting(KEY),encoding='utf-8')
    pathlib.Path('rc-seeded-other.json').write_text(setting(OTHER),encoding='utf-8')
    print('PASS synthetic old-schema seed: chat histories, managed assets, note/version, project/tasks/settings')
def business():
    return { 'files':rows("SELECT id,name,relative_path,mime_type,size_bytes,folder,availability FROM file_assets WHERE relative_path IN (?,?) ORDER BY id",(FILE,IMAGE)),
             'file_hashes':{f:hash_(root/f) for f in [FILE,IMAGE]},
             'unmanaged_skill_sha':None if phase=='restored' else hash_(root/SKILL),
             'managed_skill':managed_state(),
             'notes':rows("SELECT id,title,folder,tags,body,updated_at FROM notes WHERE title='RC synthetic preserved note'"),
             'note_versions':rows("SELECT note_id,title,folder,tags,body,created_at FROM note_versions WHERE title='RC older title'"),
             'projects':rows("SELECT id,name,description,status,created_at,updated_at FROM projects WHERE name='RC synthetic preserved project'"),
             'tasks':rows("SELECT id,title,description,status,priority,project_id,created_at,updated_at FROM tasks WHERE title LIKE 'RC synthetic % task' ORDER BY id"),
             'settings':{k:setting(k) for k in ['native.language','native.theme','updates.auto','provider.kind','provider.name','provider.model','provider.url']},
             'bots':rows("SELECT id,name,instructions FROM bots WHERE id=77")}
def protected():
    assert one('PRAGMA integrity_check')=='ok'
    for (v,) in db.execute('SELECT value FROM settings'):assert VAULT not in v,'Synthetic vault marker persisted in DB'
    for p in [root/'.vestra'/'workspace.db',root/'.vestra'/'workspace.db-wal']:
        if p.exists():
            raw=p.read_bytes();assert VAULT.encode() not in raw and VAULT.encode('utf-16le') not in raw,'Synthetic vault bytes persisted'
    error_free()
def flattened(k):return [turn for chat in sorted(data(k)['chats'],key=lambda x:x['id']) for turn in chat['turns']]
def check_archive(k,archive):assert data(k)['archived']==[archive]
def original_backup(k):
    return setting('native.chats.before-single-timeline'+('' if k==KEY else '.bot.77'))
def before():
    protected();assert flattened(KEY)==MAIN;assert flattened(OTHER)==SECOND
    check_archive(KEY,ARCH1);check_archive(OTHER,ARCH2)
    assert len(data(KEY)['chats'])==1,'Delivered old RC must actually reopen and combine main history'
    assert json.loads(original_backup(KEY))==json.loads(pathlib.Path('rc-seeded-main.json').read_text()),'Old original history backup lost'
    assert not wire(),'Old startup unexpectedly invoked configured model'
    base={'business':business(),'main':data(KEY),'other':data(OTHER),'old_main_backup':original_backup(KEY),'old_other_backup':original_backup(OTHER)}
    assert len(base['business']['files'])==2 and len(base['business']['notes'])==1 and len(base['business']['note_versions'])==1 and len(base['business']['tasks'])==2 and len(base['business']['projects'])==1
    pathlib.Path('rc-baseline.json').write_text(json.dumps(base),encoding='utf-8')
    print('PASS actual delivered RC1: all history markers, raw original backup, managed bytes, note/version, tasks, project, settings')
def baseline():return json.loads(pathlib.Path('rc-baseline.json').read_text(encoding='utf-8'))
def unchanged():
    protected();base=baseline()
    if phase=='restored':
        assert not (root/SKILL).exists(),'Unmanaged skill must not be silently copied into a fresh authorized root'
        assert base['business']['unmanaged_skill_sha'] is not None
        base['business']['unmanaged_skill_sha']=None
    assert business()==base['business'],'Legacy business rows/settings/managed file bytes changed'
    assert original_backup(KEY)==base['old_main_backup'],'Original pre-single-history backup changed'
    check_archive(KEY,ARCH1);check_archive(OTHER,ARCH2)
    old=base['main']['chats'][0]
    active=data(KEY)['chats'];assert len(active)==1 and active[0]['id']==old['id']
    assert active[0]['turns'][:len(MAIN)]==MAIN and active[0].get('attachments',[])==old.get('attachments',[])
    assert flattened(OTHER)==SECOND
def secondary():
    unchanged();assert len(data(OTHER)['chats'])==1
    base=baseline()
    if len(base['other']['chats'])>1:assert json.loads(original_backup(OTHER))==base['other'],'Secondary raw original not retained'
    elif base['old_other_backup'] is not None:assert original_backup(OTHER)==base['old_other_backup']
def queue():
    raw=setting('native.chat.queue');return json.loads(raw)['messages'] if raw else []
def completed():
    secondary();turns=flattened(KEY);assert len(turns)==len(MAIN)+4
    for i in range(2):
        assert turns[len(MAIN)+2*i]==[True,PROMPTS[i]]
        assert turns[len(MAIN)+2*i+1][0] is False and REPLIES[i] in turns[len(MAIN)+2*i+1][1]
    assert not queue();assert [r['prompt'] for r in wire()]==PROMPTS
def capture():
    completed();pathlib.Path('rc-source-oracle.json').write_text(json.dumps({'business':business(),'main':data(KEY),'other':data(OTHER),'old_main_backup':original_backup(KEY),'old_other_backup':original_backup(OTHER)}),encoding='utf-8')
def restored():
    completed();expected=json.loads(pathlib.Path('rc-source-oracle.json').read_text(encoding='utf-8'))
    if phase=='restored':
        assert not (root/SKILL).exists(),'Unmanaged file unexpectedly restored'
        expected['business']['unmanaged_skill_sha']=None
    assert business()==expected['business'] and data(KEY)==expected['main'] and data(OTHER)==expected['other']
    if phase=='restored':print('PASS exact approved canonical managed v2 bytes, both approval versions, and deliberate unmanaged skill exclusion in fresh restored root')
    else:print('PASS original unmanaged file exact hash and managed approved versions unchanged')
    assert original_backup(KEY)==expected['old_main_backup'] and original_backup(OTHER)==expected['old_other_backup']
if phase=='seed':seed()
elif phase=='before':before()
elif phase=='after':unchanged();assert flattened(KEY)==MAIN and not wire()
elif phase=='secondary':secondary();assert not wire()
elif phase=='queue-wait':
    secondary();assert flattened(KEY)==MAIN+[[True,PROMPTS[0]]]
    messages=queue();assert len(messages)==1 and messages[0]['prompt']==PROMPTS[1] and messages[0]['state']=='Waiting'
    assert [r['prompt'] for r in wire()]==[PROMPTS[0]]
elif phase in ('queue-done','restart'):completed()
elif phase=='source-snapshot':capture()
elif phase in ('source-unchanged','restored'):restored()
else:raise AssertionError(phase)
if phase not in ('seed','before'):print('PASS RC exact legacy oracle',phase,'history turns',len(flattened(KEY)),'model calls',len(wire()),'queued',len(queue()))
