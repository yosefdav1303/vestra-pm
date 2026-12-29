"""What is stored: the conversations with their first words, the routines and the reports."""
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1]); saved = json.loads(db.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()[0])
print("STATE", sys.argv[2], "| open chat", saved.get("current"))
for chat in saved["chats"]:
    print("  chat", chat["id"], repr(chat["title"]), [("saya: " if mine else "bot: ") + words[:28].replace("\n", " ") for mine, words in chat["turns"]])
print("  jobs", db.execute("SELECT count(*) FROM bot_jobs").fetchone(), "reports", db.execute("SELECT id,title,status FROM bot_runs").fetchall())
