"""Isolated synthetic installed Word chart acceptance assertions."""
import pathlib,sys,json,time,sqlite3,hashlib,zipfile,io,shutil,base64
from docx import Document
from PIL import Image
from pptx import Presentation
from pptx.chart.data import CategoryChartData
import openpyxl
from decimal import Decimal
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

def pptx_saved():return sorted((root/"Exports").glob("*.pptx"))
def pending_pptx():
 waiting=[d for d in deed("Sales forecast") if d["state"]=="Waiting" and isinstance(d["kind"],dict) and "Proposed" in d["kind"]]
 assert len(waiting)==1,[(d["state"],list(d["kind"])) for d in deed("Sales forecast")]
 d=waiting[0];o=d["kind"]["Proposed"][0]["ExportPptx"]
 assert pathlib.Path(o["source"]).resolve()==source().resolve()
 assert o["source_sha256"]==original_hash() and len(o["review_sha256"])==64
 assert o["chart_required"] and "30 complete monthly records" in o["draft"] and "2.374.665.855" in o["draft"]
 log({"phase":phase,"turn":d["turn"],"source_sha256":o["source_sha256"],"review_sha256":o["review_sha256"]})
 return d,o
def as_number(value):
 if isinstance(value,(int,float)):return Decimal(str(value))
 s=str(value).strip().replace("Rp","").replace(" ","").replace(".","").replace(",",".")
 return Decimal(s)
def pptx_receipts(n):
 out=pptx_saved();assert len(out)==n,out
 ds=deed("Sales forecast")
 results=[d for d in ds if d["state"]=="Done" and isinstance(d["kind"],dict) and "PresentationCopy" in d["kind"]]
 assert len(results)==n
 wb=openpyxl.load_workbook(source(),data_only=True)
 ws=next(sheet for sheet in wb.worksheets if "Omzet_IDR" in [c.value for c in sheet[1]])
 source_rows=list(ws.values)
 col=list(source_rows[0]).index("Omzet_IDR")
 oracle=[as_number(row[col]) for row in source_rows[1:]]
 assert len(oracle)==30 and sum(oracle)==8118700000
 expected=[344800523.4192277,353242233.61626345,437200987.85450834,442602441.3023263,394304458.3404155,402515210.6184184]
 seen=[]
 for result in results:
  path=pathlib.Path(result["kind"]["PresentationCopy"]).resolve()
  assert path in out and path.is_file()
  approvals=[d for d in ds if d["turn"]==result["turn"] and d["state"]=="Kept" and isinstance(d["kind"],dict) and "Proposed" in d["kind"]]
  assert len(approvals)==1
  order=approvals[0]["kind"]["Proposed"][0]["ExportPptx"]
  assert order["source_sha256"]==original_hash() and pathlib.Path(order["source"]).resolve()==source().resolve() and len(order["review_sha256"])==64
  with zipfile.ZipFile(path) as z:
   assert z.testzip() is None
   for i in range(1,4):
    chart=z.read(f"ppt/charts/chart{i}.xml");assert b"c:externalData" in chart
    data=openpyxl.load_workbook(io.BytesIO(z.read(f"ppt/embeddings/data{i}.xlsx")),data_only=True)
    assert data["Data"].max_row>1
   data=openpyxl.load_workbook(io.BytesIO(z.read("ppt/embeddings/data1.xlsx")),data_only=True)["Data"]
   rows=list(data.values)[1:]
  assert len(rows)==36 and all(as_number(row[1])==want for row,want in zip(rows[:30],oracle))
  assert all(row[1] is None for row in rows[30:])
  forecast=[r[2] for r in rows[-6:]]
  assert all(abs(x-y)/y<=0.001 for x,y in zip(forecast,expected)),forecast
  presentation=Presentation(path)
  charts=[shape.chart for slide in presentation.slides for shape in slide.shapes if shape.has_chart]
  assert len(presentation.slides)>=6 and len(charts)==3 and len(charts[0].series)==2
  line=charts[0];chart_values=[list(series.values) for series in line.series]
  assert all(len(values)==len(rows) for values in chart_values)
  assert all((a is None and b is None) or (a is not None and b is not None and abs(a-b)<=abs(b)*1e-12+1e-8) for values,col in zip(chart_values,(1,2)) for a,b in zip(values,[r[col] for r in rows]))
  output_sha=hashfile(path)
  seen.append(path)
  if path.name=="Sales forecast.pptx":
   first=pathlib.Path("m1-pptx-first.sha")
   if first.exists():assert first.read_text()==output_sha,"old PPTX overwritten"
   else:first.write_text(output_sha)
   edit_data=CategoryChartData();edit_data.categories=[r[0] for r in rows]
   changed=forecast[-1]+12345;chart_values[1][-1]=changed
   for series,values in zip(line.series,chart_values):edit_data.add_series(series.name,values)
   line.replace_data(edit_data);presentation.save("m1-forecast-edit-probe.pptx")
   edited=Presentation("m1-forecast-edit-probe.pptx")
   edited_line=next(shape.chart for slide in edited.slides for shape in slide.shapes if shape.has_chart)
   assert abs(edited_line.series[1].values[-1]-changed)<=1e-6
   assert hashfile(path)==output_sha
   shutil.copyfile(path,"m1-forecast.pptx")
  log({"phase":phase,"turn":result["turn"],"output":str(path),"output_sha256":output_sha,"source_sha256":order["source_sha256"],"review_sha256":order["review_sha256"],"history_total":8118700000,"forecast":forecast})
 assert len(set(seen))==n
 print("EXACT_PPTX_SOURCE_RECEIPTS_EDITABLE_CHART_PASS",n)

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

elif phase in ("pptx_cancel_before","pptx_accept_before","pptx_stale_before","pptx_second_before"):
 assert_workspace_unchanged();assert hashfile(source())==original_hash()
 pending_pptx()
 assert len(pptx_saved())==(1 if phase in ("pptx_stale_before","pptx_second_before") else 0)
 receipts(2)
elif phase=="pptx_cancelled":
 assert_workspace_unchanged();assert not pptx_saved()
 assert any(d["state"]=="Kept" and "ExportPptx" in d["kind"].get("Proposed",[{}])[0] for d in deed("Sales forecast") if isinstance(d["kind"],dict))
 assert not any(d["state"]=="Waiting" for d in deed("Sales forecast"))
elif phase=="pptx_mutate_source":
 pending_pptx();assert len(pptx_saved())==1
 source().write_bytes(b"Synthetic file changed after presentation preview");assert hashfile(source())!=original_hash()
elif phase=="pptx_stale_failed":
 assert_workspace_unchanged();assert len(pptx_saved())==1
 assert sum(isinstance(d["state"],dict) and "Failed" in d["state"] for d in deed("Sales forecast"))>=2
 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",source())
 assert hashfile(source())==original_hash()
 pptx_receipts(1)
elif phase in ("pptx_approved","pptx_second_approved"):
 assert_workspace_unchanged();assert hashfile(source())==original_hash()
 pptx_receipts(1 if phase=="pptx_approved" else 2)
 receipts(2)
else:raise AssertionError(phase)
print("PASS",phase)
