import json, sqlite3, sys, pathlib
case, phase, dbpath = sys.argv[1:4]
assert case in ('ordinary','partial','full','mixedfull','fullid','malformed')
assert phase in ('seed','verify')
root = pathlib.Path(dbpath)
def named(prefix, n):
    return prefix if n == 1 else f'{prefix}-{n}'
rawprefix, mapprefix = 'native.chats.before-single-timeline', 'native.chats.single-timeline-map'
turns = [[True,'QA_RETENTION_FIRST_QUESTION'],[False,'QA_RETENTION_FIRST_ANSWER'],[True,'QA_RETENTION_SECOND_QUESTION'],[False,'QA_RETENTION_SECOND_ANSWER']]
archived = [{'id':8,'title':'Archived','turns':[[True,'QA_RETENTION_ARCHIVE']], 'unknown_archive':True}]
source = {'folders':[],'current':2,'archived':archived,'chats':[{'id':2,'title':'Second','turns':turns[2:]},{'id':1,'title':'First','turns':turns[:2],'future_metadata':{'unique':'preserve'}}]}
raw = '{QA_RETENTION_PRIVATE_MALFORMED' if case=='malformed' else json.dumps(source, indent=2)
held={}
for n in range(1,21):
    if case in ('full','fullid') or case=='mixedfull' and n%2==0 or case=='partial' and n==2:
        held[named(rawprefix,n)] = json.dumps({'unique_original':n})
    if case in ('full','fullid') or case=='mixedfull' and n%2==1 or case=='partial' and n==1:
        held[named(mapprefix,n)] = json.dumps({'unique_map':n})
with sqlite3.connect(root) as db:
    if phase=='seed':
        values={'native.chats':raw,**held}
        db.executemany('INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value',values.items())
        db.commit()
        pathlib.Path('retention-baseline.json').write_text(json.dumps(values,indent=2),encoding='utf-8')
    else:
        actual=dict(db.execute("SELECT key,value FROM settings WHERE key='native.chats' OR key LIKE 'native.chats.before-single-timeline%' OR key LIKE 'native.chats.single-timeline-map%'"))
        assert all(actual.get(k)==v for k,v in held.items()), 'preexisting bytes changed'
        if case in ('full','mixedfull','fullid','malformed'):
            assert actual=={'native.chats':raw,**held}, 'source or slot added/changed at cap'
        else:
            n=3 if case=='partial' else 1
            assert actual[named(rawprefix,n)]==raw
            assert set(actual)=={'native.chats',*held,named(rawprefix,n),named(mapprefix,n)}, 'unexpected backups'
            merged=json.loads(actual['native.chats'])
            assert len(merged['chats'])==1 and merged['chats'][0]['turns']==turns
            assert merged['archived']==archived or merged['archived'][0]['turns']==archived[0]['turns']
            mapping=json.loads(actual[named(mapprefix,n)])
            assert mapping == {'timeline':9,'origins':{'1':{'offset':0,'count':2},'2':{'offset':2,'count':2}}}, 'unexpected mapping'
        print('PASS synthetic byte and timeline oracle',case,phase)
