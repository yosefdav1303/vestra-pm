"""An earlier conversation, a task and the stand-in for an AI."""
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); now = int(time.time())
def put(key, value):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", (key, value, now))
for key, value in {"native.onboarded": "1", "native.bot_intro": "1", "native.language": "id", "native.theme": "dark", "provider.kind": "ollama", "provider.name": "Ollama", "provider.model": "fake", "provider.url": "http://127.0.0.1:11434"}.items():
    put(key, value)
turns = [[True, "berapa stok semen di toko?"], [False, "Stok semen tinggal **42 sak**. Itu cukup untuk sekitar lima hari."], [True, "kalau pasir?"], [False, "Pasir masih 6 kubik, aman sampai akhir bulan."]]
put("native.chats", json.dumps({"folders": [], "chats": [{"id": 1, "title": "Stok toko", "folder": "", "turns": turns}], "archived": [], "current": 1}))
db.execute("INSERT INTO tasks(title,status,priority,created_at,updated_at) VALUES('Telepon pemasok','todo','high',?,?)", (now, now))
db.commit(); print("task", db.execute("SELECT id FROM tasks").fetchall())
