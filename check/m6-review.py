"""Synthetic installed M1 acceptance assertions; paths local only."""
import pathlib,sys,json,time,sqlite3,hashlib,zipfile,io,shutil
import openpyxl,datetime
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

def base(name):return fixtures/name
def copy(name):return fixtures/(name[:-5]+"_fixed.xlsx")
def unchanged(name):
 assert hashfile(base(name))==pathlib.Path(name+".sha").read_text()
def no_provider():
 assert not provider(),"provider unexpectedly received local workbook"
def preview(name,large):
 unchanged(name);assert not copy(name).exists();no_provider()
 p=[d for d in deed(name) if d["state"]=="Waiting"]
 assert len(p)==1,p
 review=current()["turns"][p[0]["turn"]][1]
 assert "Local deterministic cash-journal audit" in review,review[:1000]
 if large:
  assert "520" in review and "130" in review
  for n in range(4,521,4):assert f"F{n+1}:" in review,n
 else:
  for needle in ["Row 5","Row 4","INV-2026-102","254500000","59000000","195500000"]:assert needle in review,needle
 pathlib.Path(name+".review.txt").write_text(review,encoding="utf8")
 log({"phase":phase,"chars":len(review),"full_review":True,"review_sha":hashlib.sha256(review.encode()).hexdigest()})
assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="seed":
 conf={"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off"}
 for k,v in conf.items():put(k,v)
 db.commit();fixtures.mkdir(exist_ok=True)
 shutil.copyfile("native/src/pages/fixtures/finance_jurnal_kas_error.xlsx",base("journal.xlsx"))
 wb=openpyxl.Workbook();ws=wb.active;ws.title="Jurnal_Kas_UAT_Large"
 ws.append(["No","Tanggal","Kode_Akun","Keterangan","Debit","Kredit","Saldo_Baris"])
 balance=0
 for n in range(1,521):
  debit=1000000000 if n==1 else 0;credit=0 if n==1 else 10000+n;balance+=debit-credit
  ws.append([n,"2026-10-01","1101" if n==1 else "5101","Saldo Awal Kas" if n==1 else f"Pembelian bahan operasional harian bukti unik INV-LARGE-{n:04d} untuk audit lengkap; deskripsi sintetis panjang",debit,f"Rp {credit}" if n%4==0 else credit,balance])
 ws.append([None,None,"TOTAL","Total hardcoded salah",1,1,1])
 wb.save(base("large_journal.xlsx"))
 for name in ["journal.xlsx","large_journal.xlsx"]:pathlib.Path(name+".sha").write_text(hashfile(base(name)))
elif phase=="inspect":print(current())
elif phase=="small_before":preview("journal.xlsx",False)
elif phase=="small_cancel":
 unchanged("journal.xlsx");assert not copy("journal.xlsx").exists();assert not any(d["state"]=="Waiting" for d in deed("journal.xlsx"))
 no_provider()
elif phase in ("small_after","large_after"):
 large=phase=="large_after";name="large_journal.xlsx" if large else "journal.xlsx"
 unchanged(name);no_provider();output=copy(name);assert output.is_file()
 receipt(name,"ExcelCopy","EditExcel",output,base(name))
 book=openpyxl.load_workbook(output);ws=book.worksheets[0];cl=book["Change Log"]
 if large:
  assert ws.max_row==522 and "INV-LARGE-0520" in ws["D521"].value
  for n in range(2,521):assert ws[f"F{n+1}"].value==10000+n and ws[f"F{n+1}"].data_type=="n"
  assert [ws[c].value for c in ["E522","F522","G522"]]==["=SUM(E2:E521)","=SUM(F2:F521)","=E522-F522"]
  assert cl.max_row==134,cl.max_row
 else:
  assert ws.max_row==10
  assert sum("INV-2026-102" in str(ws.cell(r,4).value) for r in range(2,10))==1
  assert [ws[c].value for c in ["F6","E7","F7"]]==[28000000,0,3500000]
  assert [ws[c].value for c in ["E10","F10","G10","G7"]]==["=SUM(E2:E9)","=SUM(F2:F9)","=E10-F10","=SUM(E2:E7)-SUM(F2:F7)"]
  assert {"delete_duplicate","normalize_number","swap_debit_credit","replace_hardcoded_total"}<={cl.cell(r,5).value for r in range(2,cl.max_row+1)}
 caches=openpyxl.load_workbook(output,data_only=True).worksheets[0];assert caches[f"E{ws.max_row}"].value is None
 shutil.copyfile(output,pathlib.Path(output.name));log({"phase":phase,"rows":ws.max_row,"change_log_rows":cl.max_row,"source_unchanged":True,"formula_caches_unverified":True})
elif phase=="large_before":preview("large_journal.xlsx",True)
else:raise AssertionError(phase)
print("PASS",phase)
