"""Isolated synthetic installed Word chart acceptance assertions."""
import pathlib,sys,json,time,sqlite3,hashlib,zipfile,io,shutil,base64
from docx import Document
from PIL import Image
dbpath=pathlib.Path(sys.argv[1]);phase=sys.argv[2];root=dbpath.parent.parent;fixtures=pathlib.Path("m1-fixtures").resolve()
db=sqlite3.connect(dbpath,timeout=20);db.row_factory=sqlite3.Row
def raw(k):
 r=db.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone();return r[0] if r else None
def put(k,v):
 db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def current():
 data=json.loads(raw("native.chats"));return next(c for c in data["chats"] if c["id"]==data["current"])
def snapshot():return {k:[dict(r) for r in db.execute("SELECT * FROM "+k+" ORDER BY id")] for k in ("tasks","notes","projects","bot_jobs")}
def digest(b):return hashlib.sha256(b).hexdigest()
def hashfile(path):return digest(path.read_bytes())
def saved():return sorted((root/"Exports").glob("*.docx"))
def log(data):
 with open("m1-db-evidence.jsonl","a",encoding="utf8") as f:f.write(json.dumps(data)+"\n")
def deed(title):return [d for d in current().get("deeds",[]) if d["title"]==title]
def provider():
 p=pathlib.Path("m1-provider.jsonl");return [json.loads(l) for l in p.read_text(encoding="utf8").splitlines()] if p.exists() else []
def original_hash():return pathlib.Path("m1-sales-sha.txt").read_text()
def source():return fixtures/"sales.xlsx"
def assert_workspace_unchanged():
 assert snapshot()==json.loads(pathlib.Path("m1-base.json").read_text(encoding="utf8"))
 assert not provider(), "Workbook sent to model"
def pending():
 waiting=[d for d in deed("Sales forecast") if d["state"]=="Waiting" and "Proposed" in d["kind"]]
 assert len(waiting)==1,[(d["state"],list(d["kind"])) for d in deed("Sales forecast")]
 d=waiting[0];o=d["kind"]["Proposed"][0]["ExportDocxChart"]
 assert pathlib.Path(o["source"]).resolve()==source().resolve()
 assert o["source_sha256"]==original_hash() and len(o["review_sha256"])==64
 png=base64.b64decode(o["chart_preview"],validate=True)
 assert digest(png)==o["chart_sha256"]
 im=Image.open(io.BytesIO(png));im.verify()
 assert o["draft"].find("30 complete monthly records")>=0 and "2.374.665.855" in o["draft"] and ".docx" in o["draft"]
 log({"phase":phase,"turn":d["turn"],"source_sha256":o["source_sha256"],"chart_sha256":o["chart_sha256"],"review_sha256":o["review_sha256"],"draft_chars":len(o["draft"])})
 return d,o,png
def receipts(n):
 out=saved();assert len(out)==n,out
 ds=deed("Sales forecast");results=[d for d in ds if d["state"]=="Done" and "ChartDocumentCopy" in d["kind"]]
 assert len(results)==n
 seen=[]
 for result in results:
  x=result["kind"]["ChartDocumentCopy"];path=pathlib.Path(x["path"]).resolve()
  assert path in out and path.is_file() and x["output_sha256"]==hashfile(path)
  assert pathlib.Path(x["source"]).resolve()==source().resolve() and x["source_sha256"]==original_hash()
  proposals=[d for d in ds if d["turn"]==result["turn"] and d["state"]=="Kept" and "Proposed" in d["kind"]]
  assert len(proposals)==1
  o=proposals[0]["kind"]["Proposed"][0]["ExportDocxChart"]
  assert o["source_sha256"]==x["source_sha256"] and o["chart_sha256"]==x["chart_sha256"] and o["review_sha256"]==x["review_sha256"]
  preview=base64.b64decode(o["chart_preview"],validate=True)
  with zipfile.ZipFile(path) as z:
   png=z.read("word/media/chart1.png");assert png==preview and digest(png)==x["chart_sha256"]
   assert z.testzip() is None
  im=Image.open(io.BytesIO(png));w,h=im.size;im.verify()
  doc=Document(path)
  assert len(doc.inline_shapes)==1
  shape=doc.inline_shapes[0];section=doc.sections[0]
  assert shape.width<=section.page_width-section.left_margin-section.right_margin
  assert shape.height<=section.page_height-section.top_margin-section.bottom_margin
  assert abs((shape.width/shape.height)/(w/h)-1)<.01
  words="\n".join(p.text for p in doc.paragraphs)
  for expected in ["30 complete monthly records","8.118.700.000","2.374.665.855","344.800.523","353.242.234","437.200.988","442.602.441","394.304.458","402.515.211"]:
   assert expected in words, expected
  seen.append(path)
  shutil.copyfile(path,f"m1-chart-{len(seen)}.docx")
  pathlib.Path(f"m1-chart-{len(seen)}.png").write_bytes(png)
  log({"phase":phase,"turn":result["turn"],"receipt":x,"width":w,"height":h,"shape_width":shape.width,"shape_height":shape.height})
 assert len(set(seen))==n
 first=pathlib.Path("m1-first.sha")
 if n==1:
  if first.exists():assert hashfile(out[0])==first.read_text()
  else:first.write_text(hashfile(out[0]))
 if n==2:
  old=[p for p in out if p.name=="Sales forecast.docx"]
  assert len(old)==1 and hashfile(old[0])==first.read_text(),"old DOCX overwritten"
 print("EXACT_SOURCE_RECEIPTS_AND_CHART_PASS",n)
assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="seed":
 conf={"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off"}
 for k,v in conf.items():put(k,v)
 db.commit()
 fixtures.mkdir(exist_ok=True)
 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",source())
 pathlib.Path("m1-base.json").write_text(json.dumps(snapshot()),encoding="utf8")
 pathlib.Path("m1-sales-sha.txt").write_text(hashfile(source()))
 assert not saved()
elif phase=="inspect":
 print("Deeds",[(d["title"],d["state"]) for d in current().get("deeds",[])])
elif phase in ("cancel_before","accept_before","stale_before","second_before"):
 assert_workspace_unchanged();assert hashfile(source())==original_hash()
 pending()
 assert len(saved())==(1 if phase in ("stale_before","second_before") else 0)
elif phase=="cancelled":
 assert_workspace_unchanged();assert not saved()
 assert any(d["state"]=="Kept" for d in deed("Sales forecast"))
 assert not any(d["state"]=="Waiting" for d in deed("Sales forecast"))
elif phase=="mutate_source":
 pending();assert len(saved())==1
 source().write_bytes(b"Synthetic file changed after preview");assert hashfile(source())!=original_hash()
elif phase=="stale_failed":
 assert_workspace_unchanged();assert len(saved())==1
 assert any(isinstance(d["state"],dict) and "Failed" in d["state"] for d in deed("Sales forecast"))
 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",source())
 assert hashfile(source())==original_hash()
 receipts(1)
elif phase in ("approved","second_approved"):
 assert_workspace_unchanged();assert hashfile(source())==original_hash()
 receipts(1 if phase=="approved" else 2)
else:raise AssertionError(phase)
print("PASS",phase)
