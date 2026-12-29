"""A note with a flow that a bot saved, on top of seed.py."""
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); now = int(time.time())
print([r[1:3] for r in db.execute("PRAGMA table_info(notes)")])
body = "Ini alur pesanan toko.\n\n```mermaid\nflowchart TD\n    A[Pesanan masuk] --> B{Stok ada?}\n    B -->|Ya| C[Siapkan barang]\n    B -->|Tidak| D[Pesan ke pemasok]\n    D --> C\n    C --> E[Kirim]\n```\n\nSetelah itu catat pembayarannya."
db.execute("INSERT INTO notes(title,content,created_at,updated_at) VALUES('Alur dari Bot',?,?,?)", (body, now, now)); db.commit()
