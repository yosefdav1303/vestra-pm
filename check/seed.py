"""Fills a workspace that 0.9.2 made with what a user of it may have."""
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); now = int(time.time()); day = 86400
answer = open(sys.argv[2], encoding="utf-8").read().strip()
def put(key, value):
    db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", (key, value, now))
def project(name, status, at):
    return db.execute("INSERT INTO projects(name,description,status,color,created_at,updated_at) VALUES(?,'',?,'#5b9dff',?,?)", (name, status, at, at)).lastrowid
def task(title, project, due, at):
    db.execute("INSERT INTO tasks(title,status,priority,project_id,due_date,created_at,updated_at) VALUES(?,'todo','high',?,?,?,?)", (title, project, due, at, at))
put("native.onboarded", "1"); put("native.bot_intro", "1"); put("native.language", "id")
live = project("Product launch", "active", now - 9 * day)
hidden = project("Buka Toko Bangunan", "archived", now - 600)
for i, title in enumerate(["Tentukan lokasi dan anggaran toko", "Urus perizinan", "Pilih supplier", "Pasang aplikasi kasir", "Cek kesiapan akhir"]):
    task(title, hidden, now + (i + 7) * day, now - 60)
task("Draft brief", live, now - day, now - 5 * day); task("Kirim undangan", live, now + 3 * day, now - 5 * day)
turns = [[True, "gambarkan flow pesanan toko"], [False, answer]]
put("native.chats", json.dumps({"folders": ["Toko"], "chats": [{"id": 1, "title": "Flow pesanan", "folder": "", "turns": turns}, {"id": 2, "title": "Lama", "folder": "Toko", "turns": [[True, "halo"], [False, "Hai."]]}], "archived": [], "current": 1}))
for title in ["Tugas telat", "Ringkasan pagi"]:
    db.execute("INSERT INTO bot_runs(bot,title,body,at,sources,status) VALUES(0,?,'Isi laporan',?,'[]','pending')", (title, now * 1000))
db.commit()
