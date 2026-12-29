import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
try:
    c = db.execute(sys.argv[2]); print([d[0] for d in c.description or []])
    for r in c.fetchall(): print(r)
    db.commit()
except Exception as e: print("SQL", e)
