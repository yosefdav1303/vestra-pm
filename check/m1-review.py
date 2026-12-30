"""Synthetic installed M1 acceptance assertions; paths local only."""
import pathlib,sys,json,time,sqlite3,hashlib,zipfile,io,shutil
import openpyxl,datetime
from pptx import Presentation
from pptx.chart.data import CategoryChartData
dbpath=pathlib.Path(sys.argv[1]);phase=sys.argv[2];root=dbpath.parent.parent;fixtures=pathlib.Path("m1-fixtures").resolve()
db=sqlite3.connect(dbpath,timeout=20);db.row_factory=sqlite3.Row
def raw(k):
 r=db.execute("SELECT value FROM settings WHERE key=?",(k,)).fetchone();return r[0] if r else None
def put(k,v):
 db.execute("INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",(k,v,int(time.time())))
def current():
 data=json.loads(raw("native.chats"));return next(c for c in data["chats"] if c["id"]==data["current"])
def snapshot():return {k:[dict(r) for r in db.execute("SELECT * FROM "+k+" ORDER BY id")] for k in ("tasks","notes","projects","bot_jobs")}
def hashfile(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def saved():return sorted((root/"Exports").glob("*.pptx"))
def stockcopies():return sorted(fixtures.glob("stock_fixed*.xlsx"))
def log(data):
 with open("m1-db-evidence.jsonl","a",encoding="utf8") as f:f.write(json.dumps(data)+"\n")
def deed(title):return [d for d in current().get("deeds",[]) if d["title"]==title]
def provider():
 p=pathlib.Path("m1-provider.jsonl");return [json.loads(l) for l in p.read_text(encoding="utf8").splitlines()] if p.exists() else []

def receipt(title,result_kind,proposal_kind,expected_output,expected_source):
 ds=deed(title)
 results=[d for d in ds if d["state"]=="Done" and isinstance(d["kind"],dict) and result_kind in d["kind"]]
 assert len(results)==1,(title,results)
 result=results[0];actual_path=pathlib.Path(result["kind"][result_kind]).resolve()
 assert actual_path==pathlib.Path(expected_output).resolve() and actual_path.is_file(),(actual_path,expected_output)
 approvals=[d for d in ds if d["turn"]==result["turn"] and d["state"]=="Kept" and isinstance(d["kind"],dict) and "Proposed" in d["kind"]]
 assert len(approvals)==1,(title,approvals)
 order=approvals[0]["kind"]["Proposed"][0][proposal_kind]
 assert len(order["review_sha256"])==64 and all(c in "0123456789abcdef" for c in order["review_sha256"]),order
 if expected_source is not None:
  assert pathlib.Path(order["source"]).resolve()==pathlib.Path(expected_source).resolve()
  assert order["source_sha256"]==hashfile(pathlib.Path(expected_source)),order
 else:
  assert order["source"] is None and not order["source_sha256"],order
 log({"phase":"durable_receipt","title":title,"turn":result["turn"],"result_kind":result_kind,"output":str(actual_path),"output_sha256":hashfile(actual_path),"source":order["source"],"source_sha256":order["source_sha256"],"review_sha256":order["review_sha256"],"approval":"Kept","result":"Done"})
 print("DURABLE_OUTPUT_RECEIPT_PASS",title,result_kind,result["turn"])
def unchanged_source():assert hashfile(fixtures/"stock.xlsx")==pathlib.Path("m1-stock-sha.txt").read_text()
assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="seed":
 conf={"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off"}
 for k,v in conf.items():put(k,v)
 db.execute("INSERT INTO notes(title,body,updated_at) VALUES(?,?,?)",("Calc UAT","| Revenue | Cost |\n| --- | --- |\n| 100 | 70 |\n| 120 | 80 |\n\nOriginal note content",int(time.time())))
 db.commit()
 fixtures.mkdir(exist_ok=True)
 for filename in ["stock.xlsx","calc.xlsx"]:
  wb=openpyxl.Workbook();ws=wb.active;ws.title="Data"
  if filename=="stock.xlsx":
   for i,n in enumerate(("Item","Revenue","Cost","Tax","Profit","Net"),1):ws.cell(1,i,n)
   for r in range(2,8):
    ws.cell(r,1,"Synthetic "+str(r));ws.cell(r,2,100+r);ws.cell(r,3,30+r);ws.cell(r,4,2);ws.cell(r,5,"=B%d-C%d"%(r,r));ws.cell(r,6,"=E%d-D%d"%(r,r))
   ws["E5"]="=B5+C5";ws["F7"]="=E7+D7"
   ws["H2"]=datetime.date(2026,1,1);ws["I2"]=1234.56;ws["I2"].number_format='"USD" #,##0.00';ws["J2"]=True;ws["K2"]="00123";ws["L2"]="=B2-C2"
  else:
   ws["A1"]="Revenue";ws["A2"]=123456789;ws["A3"]=77
  wb.save(fixtures/filename)
 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",fixtures/"sales.xlsx")
 shutil.copyfile("native/src/pages/fixtures/finance_jurnal_kas_error.xlsx",fixtures/"journal.xlsx")
 pathlib.Path("m1-base.json").write_text(json.dumps(snapshot()),encoding="utf8")
 pathlib.Path("m1-stock-sha.txt").write_text(hashfile(fixtures/"stock.xlsx"));pathlib.Path("m1-sales-sha.txt").write_text(hashfile(fixtures/"sales.xlsx"))
 assert not stockcopies() and not saved()
elif phase=="inspect":
 print("Chats",raw("native.chats"));print("Provider",provider());
elif phase=="stalechange":
 assert any(d["state"]=="Waiting" for d in deed("stock.xlsx"));assert not stockcopies()
 unchanged_source();wb=openpyxl.load_workbook(fixtures/"stock.xlsx");wb["Data"]["B2"]=999;wb.save(fixtures/"stock.xlsx")
 pathlib.Path("m1-stock-sha.txt").write_text(hashfile(fixtures/"stock.xlsx"))
elif phase=="afterstale":
 unchanged_source();assert not stockcopies();assert any(isinstance(d["state"],dict) and "Failed" in d["state"] for d in deed("stock.xlsx")),deed("stock.xlsx")
elif phase=="valid_before":
 unchanged_source();assert not stockcopies();assert any(d["state"]=="Waiting" for d in deed("stock.xlsx"))
elif phase=="valid":
 unchanged_source();out=stockcopies();assert len(out)==1,out
 receipt("stock.xlsx","ExcelCopy","EditExcel",out[0],fixtures/"stock.xlsx")
 orig=openpyxl.load_workbook(fixtures/"stock.xlsx");fixed=openpyxl.load_workbook(out[0])
 assert fixed.sheetnames[0]=="Data" and len(fixed.sheetnames)==2 and fixed.sheetnames[1].startswith("Change Log"),fixed.sheetnames
 a=orig["Data"];b=fixed["Data"];assert a.max_row==b.max_row and a.max_column==b.max_column
 diffs=[(x.coordinate,x.value,b[x.coordinate].value) for row in a for x in row if x.value!=b[x.coordinate].value]
 assert diffs==[("E5","=B5+C5","=B5-C5"),("F7","=E7+D7","=E7-D7")],diffs
 for row in a:
  for x in row:
   assert x.data_type==b[x.coordinate].data_type and x.number_format==b[x.coordinate].number_format,(x.coordinate,x.data_type,b[x.coordinate].data_type,x.number_format,b[x.coordinate].number_format)
 logsheet=fixed[fixed.sheetnames[1]];assert logsheet.max_row==3 and {logsheet.cell(r,2).value for r in (2,3)}=={"E5","F7"}
 caches=openpyxl.load_workbook(out[0],data_only=True)
 assert caches["Data"]["E5"].value is None and caches["Data"]["F7"].value is None
 shutil.copyfile(out[0],"m1-corrected.xlsx");log({"phase":phase,"diffs":diffs,"unverified_caches":True})
elif phase=="sales_before":
 assert not saved() and any(d["state"]=="Waiting" for d in deed("Sales forecast"));assert hashfile(fixtures/"sales.xlsx")==pathlib.Path("m1-sales-sha.txt").read_text()
 assert not any(x["kind"]=="presentation" for x in provider())
elif phase=="sales_after":
 assert len(saved())==1;assert hashfile(fixtures/"sales.xlsx")==pathlib.Path("m1-sales-sha.txt").read_text()
 receipt("Sales forecast","PresentationCopy","ExportPptx",saved()[0],fixtures/"sales.xlsx")
 with zipfile.ZipFile(saved()[0]) as z:
  for i in range(1,4):
   chart=z.read(f"ppt/charts/chart{i}.xml");assert b"c:externalData" in chart
   data=openpyxl.load_workbook(io.BytesIO(z.read(f"ppt/embeddings/data{i}.xlsx")),data_only=True)
   assert data["Data"].max_row>1
  data=openpyxl.load_workbook(io.BytesIO(z.read("ppt/embeddings/data1.xlsx")),data_only=True)["Data"]
  headers=[c.value for c in data[1]];rows=list(data.values)[1:]
  assert len(rows)==36,(headers,len(rows))
  assert sum(r[1] for r in rows if r[1] is not None)==8118700000,(headers,rows)
  expected=[344800523.4192277,353242233.61626345,437200987.85450834,442602441.3023263,394304458.3404155,402515210.6184184]
  forecast=[r[2] for r in rows[-6:]]
  assert all(abs(x-y)/y<=0.001 for x,y in zip(forecast,expected)),forecast
 original_pptx=saved()[0];original_sha=hashfile(original_pptx)
 presentation=Presentation(original_pptx)
 charts=[shape.chart for slide in presentation.slides for shape in slide.shapes if shape.has_chart]
 assert len(charts)==3 and len(charts[0].series)==2
 line=charts[0];chart_values=[list(series.values) for series in line.series]
 assert all(len(values)==len(rows) for values in chart_values)
 assert all((a is None and b is None) or (a is not None and b is not None and abs(a-b)<=abs(b)*1e-12+1e-8) for values,col in zip(chart_values,(1,2)) for a,b in zip(values,[r[col] for r in rows]))
 edit_data=CategoryChartData();edit_data.categories=[r[0] for r in rows]
 changed=forecast[-1]+12345;chart_values[1][-1]=changed
 for series,values in zip(line.series,chart_values):edit_data.add_series(series.name,values)
 line.replace_data(edit_data);presentation.save("m1-forecast-edit-probe.pptx")
 edited=Presentation("m1-forecast-edit-probe.pptx");edited_line=next(shape.chart for slide in edited.slides for shape in slide.shapes if shape.has_chart)
 assert abs(edited_line.series[1].values[-1]-changed)<=1e-6
 assert hashfile(original_pptx)==original_sha,"independent chart edit modified original presentation"
 shutil.copyfile(original_pptx,"m1-forecast.pptx");log({"phase":phase,"history_total":8118700000,"forecast":forecast,"independent_editable_chart_probe":changed})
elif phase=="generic_before":
 assert len(saved())==1 and any(d["state"]=="Waiting" for d in deed("Synthetic proposal"))
elif phase=="generic_cancel":
 assert len(saved())==1 and any(d["state"]=="Kept" for d in deed("Synthetic proposal"))
elif phase=="generic_after":
 assert len(saved())==2
 file=None
 for candidate in saved():
  with zipfile.ZipFile(candidate) as z:
   xml=b"".join(z.read(n) for n in z.namelist() if n.startswith("ppt/slides/slide") and n.endswith(".xml"))
  if b"Synthetic proposal" in xml:
   assert b"not independently verified" in xml;file=candidate;break
 assert file is not None
 receipt("Synthetic proposal","PresentationCopy","ExportPptx",file,None)
 assert len(Presentation(file).slides)>0
 shutil.copyfile(file,"m1-generic-proposal.pptx")
elif phase=="calc":
 d=current().get("deeds",[]);assert any(x["kind"]=="Calculation" and "=SUM(A2:A3)" in x["note"] and "SHA256" in x["note"] for x in d),d
 assert any(not mine and "123456866" in text for mine,text in current()["turns"])
 assert any(x["kind"]=="calc_plan" and "123456789" not in x["input"] for x in provider())
 assert len(saved())==2 and len(stockcopies())==1
elif phase=="calc_sales":
 assert any(d["kind"]=="Calculation" and "=SUM(B2:B31)" in d["note"] for d in current()["deeds"])
 assert any(not mine and "8118700000" in text for mine,text in current()["turns"])
 assert hashfile(fixtures/"sales.xlsx")==pathlib.Path("m1-sales-sha.txt").read_text()
elif phase=="sales_formula":
 out=fixtures/"sales_fixed.xlsx";assert out.is_file()
 assert hashfile(fixtures/"sales.xlsx")==pathlib.Path("m1-sales-sha.txt").read_text()
 orig=openpyxl.load_workbook(fixtures/"sales.xlsx");copy=openpyxl.load_workbook(out)
 a=orig["Penjualan_Bulanan"];b=copy["Penjualan_Bulanan"];assert b["Z2"].value=="=SUM(B2:B31)"
 assert all((x.value,x.data_type,x.number_format)==(b[x.coordinate].value,b[x.coordinate].data_type,b[x.coordinate].number_format) for row in a for x in row)
 assert openpyxl.load_workbook(out,data_only=True)["Penjualan_Bulanan"]["Z2"].value is None
 shutil.copyfile(out,"m1-sales-formula.xlsx")
elif phase=="journal":
 assert any(not mine and all(v in text for v in ("258000000","68000000","190000000")) for mine,text in current()["turns"])
 assert any(d["kind"]=="Calculation" and "=SUM(E2:E10)-SUM(F2:F10)" in d["note"] for d in current()["deeds"])
elif phase=="note_before":
 body=db.execute("SELECT body FROM notes WHERE title='Calc UAT'").fetchone()[0];assert "Local calculation snapshot" not in body
elif phase=="note_after":
 row=db.execute("SELECT id,body FROM notes WHERE title='Calc UAT'").fetchone();body=row["body"]
 assert all(x in body for x in ("Total Revenue = 220","=SUM(A2:A3)","Original note content","Local calculation snapshot")),body
 receipt=json.loads(raw("notes.calc-receipts."+str(row["id"])))
 assert len(receipt)==1 and receipt[0]["block"] in body and "=SUM(A2:A3)" in receipt[0]["details"],receipt
 baseline=json.loads(pathlib.Path("m1-base.json").read_text());now=snapshot()
 for table in ("tasks","projects","bot_jobs"):assert now[table]==baseline[table]
 assert [n for n in now["notes"] if n["id"]!=row["id"]]==[n for n in baseline["notes"] if n["id"]!=row["id"]]
else:raise AssertionError(phase)
if phase!="seed" and phase not in ("note_after",):
 assert snapshot()==json.loads(pathlib.Path("m1-base.json").read_text()),"unexpected workspace task/note/project/job changes"
log({"phase":phase,"pass":True})
print("PASS",phase)
