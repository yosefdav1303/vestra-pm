import json, sqlite3, sys, pathlib
case, phase, dbpath = sys.argv[1:4]
assert case == 'mixedbot' and phase in ('seed','verify')
def named(prefix, n, bot=None):
    key = prefix if n==1 else f'{prefix}-{n}'
    return key if bot is None else f'{key}.bot.{bot}'
rawprefix, mapprefix = 'native.chats.before-single-timeline','native.chats.single-timeline-map'
healthy={'folders':[],'current':1,'archived':[{'id':8,'title':'Healthy archive','turns':[[True,'QA_HEALTHY_ARCHIVE']], 'unknown_archive':True}],'chats':[{'id':1,'title':'Healthy','turns':[[True,'QA_HEALTHY_QUESTION'],[False,'QA_HEALTHY_ANSWER']]}]}
held={'folders':[],'current':2,'archived':[{'id':8,'title':'Held archive','turns':[[True,'QA_HELD_ARCHIVE']], 'unknown_archive':True}],'chats':[{'id':2,'title':'Second','turns':[[True,'QA_HELD_SECOND_QUESTION'],[False,'QA_HELD_SECOND_ANSWER']]},{'id':1,'title':'First','turns':[[True,'QA_HELD_QUESTION'],[False,'QA_HELD_ANSWER']],'future_metadata':{'unique':'preserve'}}]}
values={'native.chats':json.dumps(healthy,indent=2),'native.chats.bot.77':json.dumps(held,indent=2),named(rawprefix,1):json.dumps({'healthy_original':1}),named(mapprefix,1):json.dumps({'healthy_map':1})}
for n in range(1,21):
    values[named(rawprefix,n,77)] = json.dumps({'held_original':n})
    values[named(mapprefix,n,77)] = json.dumps({'held_map':n})
with sqlite3.connect(dbpath) as db:
    if phase=='seed':
        db.execute("INSERT INTO bots(id,name,instructions) VALUES(77,'QA held secondary','')")
        db.executemany('INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value',values.items())
        db.commit()
        pathlib.Path('retention-baseline.json').write_text(json.dumps(values,indent=2),encoding='utf-8')
    else:
        actual=dict(db.execute("SELECT key,value FROM settings WHERE key='native.chats' OR key LIKE 'native.chats.bot.%' OR key LIKE 'native.chats.before-single-timeline%' OR key LIKE 'native.chats.single-timeline-map%'"))
        assert actual==values, 'active source, archive metadata or preexisting backup bytes changed'
        print('PASS exact both-bot source, archive metadata and 42 preexisting backup/map bytes',phase)
