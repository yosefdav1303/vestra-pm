import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
for key, value in db.execute("SELECT key,value FROM settings WHERE key LIKE 'native.chats%'"):
    v = json.loads(value)
    for c in v["chats"]:
        if c["id"] != v["current"]: continue
        print(f"[{key}] chat {c['id']} '{c['title']}' of {len(v['chats'])}, {len(c['turns'])} turns")
        for at, (mine, words) in list(enumerate(c["turns"]))[-int(sys.argv[2]):]: print(f"  {at} {'ME ' if mine else 'BOT'}: {words}")
