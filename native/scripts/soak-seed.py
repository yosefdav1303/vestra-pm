# Fills the soak workspace: a note with 20 screenshots, a plain note, and every desktop widget.
import json, os, random, sqlite3, sys
from PIL import Image, ImageDraw
root, scenario = sys.argv[1], sys.argv[2]
os.makedirs(root + "/Files/Notes", exist_ok=True)
db = sqlite3.connect(root + "/.vestra/workspace.db")
db.execute("delete from notes")
lines = []
for i in range(20 if scenario == "main-images" else 0):
    image = Image.new("RGB", (2560, 1440), (20 + i * 7, 30, 60))
    draw = ImageDraw.Draw(image)
    random.seed(i)
    for _ in range(400):
        x, y = random.randrange(2500), random.randrange(1400)
        draw.rectangle((x, y, x + 60, y + 14), fill=tuple(random.randrange(256) for _ in "rgb"))
    rel = f"Files/Notes/shot-{i}.png"
    image.save(root + "/" + rel)
    row = db.execute("insert into file_assets(name,relative_path,mime_type,size_bytes,folder,created_at,updated_at) values(?,?,'image/png',?,'Notes',1,1)", (f"shot-{i}.png", rel, os.path.getsize(root + "/" + rel)))
    lines.append(f"![shot-{i}.png](vestra-file:{row.lastrowid})\n")
db.execute("insert into notes(title,folder,body,updated_at) values('Screens','Inbox',?,1800000000)", ("\n".join(["Notes"] + lines),))
db.execute("insert into notes(title,folder,body,updated_at) values('Plain','Inbox','hello',1700000000)")
if scenario == "widgets":
    db.execute("insert or replace into settings(key,value,updated_at) values('widgets.shown',?,1)", (json.dumps(["note", "today", "capture", "focus", "calendar", "sprint"]),))
db.commit()
print("seeded", scenario, len(lines))
