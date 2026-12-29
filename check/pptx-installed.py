import sqlite3, json, pathlib, time, sys, hashlib, shutil, posixpath
from zipfile import ZipFile
from io import BytesIO
from pptx import Presentation
from openpyxl import load_workbook
import xml.etree.ElementTree as ET
db=pathlib.Path(sys.argv[1]); phase=sys.argv[2]
assert db.is_file(),db
root=db.parent.parent; exp=root/"Exports"
con=sqlite3.connect(db,timeout=20)
if phase=="seed":
 for k,v in {"native.onboarded":"1","native.bot_intro":"1","native.language":"id","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434"}.items():
  con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
 state={"folders":[],"chats":[{"id":1,"title":"Synthetic QA","folder":"","turns":[[True,"Synthetic source only"],[False,"Ready for test."]]}],"archived":[],"current":1}
 con.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",("native.chats",json.dumps(state),int(time.time())))
 con.commit()
 assert not exp.exists() or not list(exp.iterdir())
 print("seeded clean synthetic provider")
 sys.exit(0)
if phase=="inspect":
 print("settings",[(k,v) for k,v in con.execute("SELECT key,value FROM settings WHERE key LIKE 'provider.%' OR key LIKE 'native.chats%'")]);sys.exit(0)
assert con.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
row=con.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
assert row
state=json.loads(row[0]); current=next(c for c in state["chats"] if c["id"]==state["current"])
docs=current["documents"]
pptxs=list(exp.glob("*.pptx")); docxs=list(exp.glob("*.docx"))
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def validate(p):
 with ZipFile(p) as z:
  names=set(z.namelist())
  for name in names:
   if name.endswith((".xml",".rels")):
    xml=ET.fromstring(z.read(name))
    if name.endswith(".rels"):
     folder="" if name=="_rels/.rels" else name.split("/_rels/")[0]
     for rel in xml:
      assert rel.get("TargetMode")!="External"
      assert posixpath.normpath(posixpath.join(folder,rel.get("Target"))) in names,(name,rel.attrib)
 return Presentation(p)
forecast=next(p for p in pptxs if "forecast" in p.stem.lower())
pr=validate(forecast)
assert any(ppt==forecast.name for ppt in docs.values()),docs
chart=next(sh.chart for sl in pr.slides for sh in sl.shapes if sh.has_chart)
assert list(chart.series[1].values)==[160000,170000,180000]
assert list(chart.series[0].values)==[None,None,None]
with ZipFile(forecast) as z:
 workbook=next(n for n in z.namelist() if n.endswith(".xlsx"))
 assert list(load_workbook(BytesIO(z.read(workbook))).active.values)==[("Period","Actual","Forecast"),("Jul",None,160000),("Aug",None,170000),("Sep",None,180000)]
texts="\n".join(sh.text for sl in pr.slides for sh in sl.shapes if sh.has_text_frame)
for token in ["$750,000","$180,000","40%","$510,000","$144,000","Assumptions:","not independently verified"]:assert token in texts,token
if phase=="forecast":
 assert len(pptxs)==1 and not docxs
 pathlib.Path("forecast-sha.txt").write_text(sha(forecast))
 print("PASS forecast saved, reopened, chart & workbook values")
else:
 assert len(pptxs)==2 and len(docxs)==1
 assert any(mine and "buat PPT forecasting tanpa data" in words for mine,words in current["turns"]), current["turns"]
 assert any(not mine and "No chart data supplied." in words for mine,words in current["turns"]), current["turns"]
 assert sha(forecast)==pathlib.Path("forecast-sha.txt").read_text()
 proposal=next(p for p in pptxs if p!=forecast)
 assert any("Draft scope" in sh.text for sl in validate(proposal).slides for sh in sl.shapes if sh.has_text_frame)
 assert all(p.name in docs.values() for p in pptxs+docxs),docs
 with ZipFile(docxs[0]) as z: assert "word/document.xml" in z.namelist()
 for p in pptxs+docxs: shutil.copyfile(p,p.name)
 print("PASS all three documents persisted after restart and original unchanged",docs)
