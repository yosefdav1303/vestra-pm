import json, sqlite3, sys, pathlib
def load(name):
    return json.loads(pathlib.Path(name).read_text(encoding='utf-8'))
def snapshot(db, path):
    # Database read only. No diagnostic writes to app workspace.
    uri=pathlib.Path(db).resolve().as_uri()+'?mode=ro'
    c=sqlite3.connect(uri,uri=True,timeout=10)
    chats=dict(c.execute("select key,value from settings where key='native.chats' or key like 'native.chats.bot.%'"))
    s={'chats':{k:json.loads(v) for k,v in chats.items()},
       'ledger':c.execute("select value from settings where key='native.make.v1'").fetchone(),
       'task_owner':dict(c.execute("select key,value from settings where key like 'native.m2.task_owner.%'")),
       'tables':{t:c.execute("select * from "+t+" order by id").fetchall() for t in ('tasks','notes','bot_jobs','bot_runs')}}
    pathlib.Path(path).write_text(json.dumps(s,ensure_ascii=True),encoding='utf-8')
    print("CONTEXT_READ_ONLY_SNAPSHOT",path)
def compare(before,after,bot,kind,cmd):
    key='native.chats' if bot==0 else 'native.chats.bot.'+str(bot)
    for k in ('ledger','task_owner','tables'):
        assert before[k]==after[k],('context changed',k)
    assert {k:v for k,v in before['chats'].items() if k!=key}=={k:v for k,v in after['chats'].items() if k!=key},'another bot history changed'
    a=before['chats'].get(key,{'chats':[]})
    b=after['chats'][key]
    if a.get('current') is not None:
        assert a['current']==b['current'],'context changed current ID'
        old=next(x for x in a['chats'] if x['id']==a['current'])
        new=next(x for x in b['chats'] if x['id']==b['current'])
        assert {x['id']:x for x in a['chats'] if x['id']!=old['id']}=={x['id']:x for x in b['chats'] if x['id']!=new['id']},'other conversations changed'
    else:
        old={'turns':[]}
        new=next(x for x in b['chats'] if x['id']==b['current'])
        assert all(x in b['chats'] for x in a['chats']),'old conversations changed'
    assert new['turns'][:len(old['turns'])]==old['turns'],'prior turns changed'
    reply='Opened the local task list. Nothing was changed.' if kind=='tasks' else 'Opened local outputs. No file was changed.'
    assert new['turns'][len(old['turns']):]==[[True,cmd],[False,reply]],'not exact neutral acknowledgement'
    for k in ('deeds','drafts','acts','attachments','documents'):
        if k in old: assert old[k]==new.get(k),('context changed existing',k)
    for k in ('archived','folders'):
        if k in a: assert a[k]==b.get(k),('context changed',k)
    print('CONTEXT_EXACT_CURRENT_AND_PREFIX_PASS',bot,b['current'],kind)
if sys.argv[1]=='snapshot':snapshot(sys.argv[2],sys.argv[3])
elif sys.argv[1]=='compare':compare(load(sys.argv[2]),load(sys.argv[3]),int(sys.argv[4]),sys.argv[5],sys.argv[6])
elif sys.argv[1]=='identical':
    assert load(sys.argv[2])==load(sys.argv[3]),'Back changed durable snapshot'
    print('CONTEXT_BACK_DURABLE_SNAPSHOT_PASS')
else: raise RuntimeError('unknown phase')
