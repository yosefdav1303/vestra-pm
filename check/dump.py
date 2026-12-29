"""Every row of the user's own tables, so two versions can be compared."""
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1]); out = {}
for table in ["projects", "tasks", "notes", "sprints", "canvases", "canvas_items", "bot_runs", "focus_sessions"]:
    try: out[table] = [list(map(str, r)) for r in db.execute(f"SELECT * FROM {table} ORDER BY id")]
    except sqlite3.OperationalError as e: out[table] = str(e)
out["chats"] = json.loads(db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])
out["settings"] = sorted(r[0] for r in db.execute("SELECT key FROM settings"))
out["version"] = db.execute("PRAGMA user_version").fetchone()[0]
json.dump(out, open(sys.argv[2], "w"), indent=1, sort_keys=True)
