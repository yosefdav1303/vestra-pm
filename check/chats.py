"""Prints the stored conversations of the first bot."""
import json, sqlite3, sys
raw = sqlite3.connect(sys.argv[1]).execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
saved = json.loads(raw[0])
print("CHATS", sys.argv[2], "open", saved["current"], [(c["id"], c["title"], len(c["turns"])) for c in saved["chats"]])
