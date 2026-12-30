"""Synthetic installed M1 acceptance assertions; paths local only."""
import pathlib,sys,json,time,sqlite3,hashlib,zipfile,io,shutil
import openpyxl,datetime,re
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

def exports():
 return sorted((root/"Exports").glob("*"))
def stockcopies():
 return sorted(fixtures.glob("stock_fixed*.xlsx"))
def latest_calc(title):
 ds=[d for d in current().get("deeds",[]) if d["title"]==title and d["kind"]=="Calculation" and d["state"]=="Done"]
 assert len(ds)==1,(title,ds)
 d=ds[0];return current()["turns"][d["turn"]][1],d["note"]
def source_receipt(details,name,range_text):
 assert "SHA256 "+hashfile(base(name)) in details,(name,details)
 assert "Range: "+range_text in details,details
def count_provider():
 return len(provider())
def record_provider():
 pathlib.Path("m425-provider-count.txt").write_text(str(count_provider()))
def unchanged_provider():
 assert count_provider()==int(pathlib.Path("m425-provider-count.txt").read_text()),"unexpected provider dispatch for deterministic route"
def check_scope_receipt(name):
 p=[d for d in deed(name) if d["state"]=="Waiting"]
 assert len(p)==1,p
 review=current()["turns"][p[0]["turn"]][1]
 order=p[0]["kind"]["Proposed"][0]["EditExcel"]
 assert order["source_sha256"]==hashfile(base(name))
 return review
def forecast(title,name,ref,range_text):
 text,details=latest_calc(title);source_receipt(details,name,range_text)
 found=re.findall(r"Result\s+(\d+)\s*=\s*([-+0-9.eE]+)",text)
 assert len(found)==12,(title,found,text)
 actual=[float(n) for i,n in found]
 assert [int(i) for i,n in found]==list(range(1,13))
 errors=[abs(a-b)/abs(b) for a,b in zip(actual,ref)]
 assert max(errors)<=0.001,(title,actual,ref,errors)
 assert all(x in details for x in ["Holt-Winters additive","alpha=0.5","beta=0.1","gamma=0.3","season=12","(30 rows)"]),details
 unchanged(name);unchanged_provider()
 log({"phase":phase,"reference":"statsmodels additive Holt-Winters fixed 0.5/0.1/0.3 season12","actual":actual,"expected":ref,"max_relative_error":max(errors),"source_sha256":hashfile(base(name)),"method":details})

assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
if phase=="seed":
 conf={"native.onboarded":"1","native.bot_intro":"1","native.language":"en","native.theme":"dark","provider.kind":"ollama","provider.name":"Ollama","provider.model":"fake","provider.url":"http://127.0.0.1:11434","bot.hands":"off"}
 for k,v in conf.items():put(k,v)
 # Synthetic old-version chat row zero with an old summary and no provenance marker.
 legacy={"folders":[],"archived":[],"current":91,"chats":[{"id":91,"title":"Synthetic legacy QA","folder":"","turns":[[True,"Old local source"],[False,"LEGACY_ROW0_PRIVATE_735194 is private local data"]],"summary":"LEGACY_SUMMARY_PRIVATE_829341","folded":1}]}
 put("native.chats",json.dumps(legacy));put("bot.learns","off")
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

 db.execute("INSERT INTO notes(title,body,updated_at) VALUES(?,?,?)",("Calc UAT","| Revenue | Cost |\n| --- | --- |\n| 100 | 70 |\n| 120 | 80 |\n\nOriginal note content",int(time.time())))
 db.commit()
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

 shutil.copyfile("native/src/pages/fixtures/company_sales_30m_forecast.xlsx",base("sales.xlsx"))
 shutil.copyfile(base("stock.xlsx"),"m425-stock-original.bin")
 pathlib.Path("m425-base.json").write_text(json.dumps(snapshot()))
 for name in ["journal.xlsx","large_journal.xlsx","stock.xlsx","sales.xlsx","calc.xlsx"]:pathlib.Path(name+".sha").write_text(hashfile(base(name)))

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

elif phase in ("ordinary_caution","shaped_caution"):
 kind=phase;calls=[p for p in provider() if p["kind"]==kind]
 assert len(calls)==1,(kind,[x["kind"] for x in provider()])
 call=calls[0]
 warning="Financial integrity: earlier chat excerpts, legacy workbook extracts, and prior assistant answers are unverified"
 assert warning in call["system"],call["system"]
 assert "LEGACY_QA_ESTIMATE_999" not in json.dumps(call["messages"]) and "Item" in call["input"],call["input"]
 assert "Earlier private context is intentionally not included" in call["system"] or "Earlier private history" in call["system"] or "Earlier private context is intentionally not included" in call["input"],call
 assert ("You write documents for Vestra" in call["system"])==(phase=="shaped_caution")
 unchanged("stock.xlsx");assert not exports() and not stockcopies()
 log({"phase":phase,"warning_found":True,"legacy_context_marked_unverified":True,"provider":"local synthetic","no_artifact":True})
elif phase=="private_prefix":
 c=current();assert c["id"]==91 and c.get("fold_private") is True,c
 assert c["summary"]=="LEGACY_SUMMARY_PRIVATE_829341"
 assert c["turns"][:2]==[[True,"Old local source"],[False,"LEGACY_ROW0_PRIVATE_735194 is private local data"]]
 assert any("195500000" in words for _,words in c["turns"]),c["turns"][-3:]
 pathlib.Path("m426-private-prefix.json").write_text(json.dumps({"id":c["id"],"turns":c["turns"],"deeds":c["deeds"],"summary":c["summary"],"folded":c["folded"]}))
 no_provider()
elif phase=="legacy_seed":
 assert any("LEGACY_QA_ESTIMATE_999" in words for mine,words in current()["turns"] if not mine)
 assert any(x["kind"]=="legacy_seed" for x in provider())
elif phase in ("privacy_padding","privacy_fold_threshold"):
 c=current();assert c.get("fold_private") is True
 pad=[x for x in provider() if x["kind"]=="padding"]
 assert pad
 if phase=="privacy_fold_threshold":
  assert len(pad)==7,pad
  grown=sum(min(len(words),3000) for _,words in c["turns"][c.get("folded",0):])
  assert len(c["turns"])>8 and grown>=15000,(len(c["turns"]),grown)
  assert not any(x["kind"]=="automatic_fold" for x in provider()),"private chat was remotely folded"
  assert c["folded"]==1 and c["summary"]=="LEGACY_SUMMARY_PRIVATE_829341",c
  log({"phase":phase,"actual_visible_capped_chars":grown,"visible_turns":len(c["turns"]),"remote_fold_calls":0,"fold_private":True})
elif phase=="privacy_sales_planner":
 calls=[x for x in provider() if x["kind"]=="excel_formula"];assert len(calls)==1,calls
 assert "Penjualan_Bulanan" in calls[0]["input"] and "Z2" in calls[0]["input"]
 assert not copy("sales.xlsx").exists()
 log({"phase":phase,"current_exact_target":True,"old_private_context_absent":True})
elif phase=="privacy_final":
 c=current();assert c["id"]==91 and c.get("fold_private") is True
 assert not any(x["kind"]=="automatic_fold" for x in provider())
 assert hashfile(base("sales.xlsx"))==pathlib.Path("sales.xlsx.sha").read_text()
 assert any("8118700000" in words for _,words in c["turns"])
 assert any("LEGACY_QA_ESTIMATE_999" in words for _,words in c["turns"])
 log({"phase":phase,"all_prior_figures_retained_local":True,"private_chat_never_folded":True})
elif phase=="scope_rejected":
 assert len([p for p in provider() if p["kind"]=="excel_scope_invalid"])==1
 assert not stockcopies() and not any(d["state"]=="Waiting" for d in deed("stock.xlsx"))
 unchanged("stock.xlsx")
elif phase=="stalechange":
 review=check_scope_receipt("stock.xlsx");assert "E5:" in review and "F7:" in review and "A8:" not in review
 assert not stockcopies();unchanged("stock.xlsx")
 w=openpyxl.load_workbook(base("stock.xlsx"));w["Data"]["B2"]=999;w.save(base("stock.xlsx"))
 pathlib.Path("m425-stale.sha").write_text(hashfile(base("stock.xlsx")))
elif phase=="afterstale":
 assert not stockcopies();assert hashfile(base("stock.xlsx"))==pathlib.Path("m425-stale.sha").read_text()
 assert any(isinstance(d["state"],dict) and "Failed" in d["state"] for d in deed("stock.xlsx")),deed("stock.xlsx")
 shutil.copyfile("m425-stock-original.bin",base("stock.xlsx"));unchanged("stock.xlsx")
elif phase=="stock_before":
 unchanged("stock.xlsx");assert not stockcopies()
 review=check_scope_receipt("stock.xlsx");assert "E5:" in review and "F7:" in review and "A8:" not in review
 pathlib.Path("stock.xlsx.review.txt").write_text(review,encoding="utf8")
elif phase=="stock_cancel":
 unchanged("stock.xlsx");assert not stockcopies();assert not any(d["state"]=="Waiting" for d in deed("stock.xlsx"))
elif phase=="stock_after":
 unchanged("stock.xlsx");out=stockcopies();assert len(out)==1,out
 receipt("stock.xlsx","ExcelCopy","EditExcel",out[0],base("stock.xlsx"))
 orig=openpyxl.load_workbook(base("stock.xlsx"));fixed=openpyxl.load_workbook(out[0])
 assert fixed.sheetnames[0]=="Data" and len(fixed.sheetnames)==2 and fixed.sheetnames[1].startswith("Change Log")
 a=orig["Data"];b=fixed["Data"];assert a.max_row==b.max_row and a.max_column==b.max_column
 diffs=[(x.coordinate,x.value,b[x.coordinate].value) for row in a for x in row if x.value!=b[x.coordinate].value]
 assert diffs==[("E5","=B5+C5","=B5-C5"),("F7","=E7+D7","=E7-D7")],diffs
 for row in a:
  for x in row:
   assert x.data_type==b[x.coordinate].data_type and x.number_format==b[x.coordinate].number_format,(x.coordinate,x.data_type,b[x.coordinate].data_type,x.number_format,b[x.coordinate].number_format)
 cl=fixed[fixed.sheetnames[1]];assert cl.max_row==3 and {cl.cell(r,2).value for r in(2,3)}=={"E5","F7"}
 caches=openpyxl.load_workbook(out[0],data_only=True)["Data"];assert caches["E5"].value is None and caches["F7"].value is None
 shutil.copyfile(out[0],"stock_fixed.xlsx");log({"phase":phase,"diffs":diffs,"source_unchanged":True,"cache_unverified":True})
elif phase=="calc":
 text,details=latest_calc("sum: Revenue");source_receipt(details,"calc.xlsx","A2:A3")
 assert "123456866" in text and "=SUM(A2:A3)" in details
 calls=[p for p in provider() if p["kind"]=="calc_plan"];assert len(calls)==1,calls
 assert "123456789" not in calls[0]["input"] and "Revenue" in calls[0]["input"],calls[0]["input"]
 unchanged("calc.xlsx");record_provider()
elif phase=="calc_sales":
 text,details=latest_calc("sum: Omzet_IDR");source_receipt(details,"sales.xlsx","B2:B31")
 assert "8118700000" in text and "=SUM(B2:B31)" in details and "(30 rows)" in details
 w=openpyxl.load_workbook(base("sales.xlsx"))["Penjualan_Bulanan"]
 assert sum(w.cell(r,2).value for r in range(2,32))==8118700000
 unchanged("sales.xlsx");unchanged_provider()
elif phase=="forecast_sales":
 forecast("holt_winters: Omzet_IDR","sales.xlsx",[344800523.4192277,353242233.61626345,437200987.85450834,442602441.3023263,394304458.3404155,402515210.6184184,406849867.4651156,414628735.5266329,422699521.76319814,430534130.5393581,487611982.98209566,491305740.53504467],"B2:B31")
elif phase=="forecast_profit":
 forecast("holt_winters: Laba_Bersih_IDR","sales.xlsx",[68685734.07552418,71326258.68566585,102647224.44133657,103999877.27415997,84978719.82449946,87542079.30211455,89217460.9654213,91510476.97601697,93743460.08425203,95984737.07760021,117018724.22147062,117583940.43068658],"E2:E31")
elif phase=="sales_formula_before":
 unchanged("sales.xlsx");assert not copy("sales.xlsx").exists()
 review=check_scope_receipt("sales.xlsx")
 assert "Z2:" in review and "=SUM(B2:B31)" in review
elif phase=="sales_formula":
 unchanged("sales.xlsx");out=copy("sales.xlsx");assert out.is_file()
 receipt("sales.xlsx","ExcelCopy","EditExcel",out,base("sales.xlsx"))
 orig=openpyxl.load_workbook(base("sales.xlsx"));fixed=openpyxl.load_workbook(out)
 a=orig["Penjualan_Bulanan"];b=fixed["Penjualan_Bulanan"];assert b["Z2"].value=="=SUM(B2:B31)"
 assert all((x.value,x.data_type,x.number_format)==(b[x.coordinate].value,b[x.coordinate].data_type,b[x.coordinate].number_format) for row in a for x in row)
 assert [(x.coordinate,x.value) for row in b for x in row if x.value is not None and (x.row>a.max_row or x.column>a.max_column)]==[("Z2","=SUM(B2:B31)")]
 assert openpyxl.load_workbook(out,data_only=True)["Penjualan_Bulanan"]["Z2"].value is None
 shutil.copyfile(out,"sales_fixed.xlsx");record_provider()
elif phase=="journal_calc":
 text,details=latest_calc("reconcile: Debit");source_receipt(details,"journal.xlsx","E2:E10")
 assert all(x in text for x in ("258000000","68000000","190000000")) and "=SUM(E2:E10)-SUM(F2:F10)" in details
 unchanged("journal.xlsx");unchanged_provider()
elif phase=="note_before":
 body=db.execute("SELECT body FROM notes WHERE title='Calc UAT'").fetchone()[0];assert "Local calculation snapshot" not in body
 unchanged_provider()
elif phase=="note_after":
 row=db.execute("SELECT id,body FROM notes WHERE title='Calc UAT'").fetchone();body=row["body"]
 assert all(x in body for x in ("Total Revenue = 220","=SUM(A2:A3)","Original note content","Local calculation snapshot")),body
 receipts=json.loads(raw("notes.calc-receipts."+str(row["id"])))
 assert len(receipts)==1 and receipts[0]["block"] in body and "=SUM(A2:A3)" in receipts[0]["details"],receipts
 unchanged_provider()
else:raise AssertionError(phase)
if phase!="seed" and phase!="inspect":
 baseline=json.loads(pathlib.Path("m425-base.json").read_text());actual=snapshot()
 for table in ("tasks","projects","bot_jobs"):assert actual[table]==baseline[table],table
 if phase not in ("note_after","privacy_final"):assert actual["notes"]==baseline["notes"]
 else:assert len(actual["notes"])==len(baseline["notes"])==1
 assert not exports(),"unexpected files exported without request"

# Check EVERY raw outbound provider message, not just the last user message.
# Derived values below are not in the freshly authorized stock or sales inputs.
if phase!="seed":
 sentinels=["LEGACY_ROW0_PRIVATE_735194","LEGACY_SUMMARY_PRIVATE_829341","LEGACY_QA_ESTIMATE_999","254500000","59000000","195500000","258000000","68000000","190000000","8118700000","123456866","344800523","68685734","Total Revenue = 220"]
 for call in provider():
  assert isinstance(call.get("messages"),list),"complete request capture missing"
  for msg in call["messages"]:
   words=str(msg.get("content",""))
   normalized=re.sub(r"(?<=\d)[ ,._](?=\d)","",words)
   leaks=[x for x in sentinels if x in words or x in normalized]
   assert not leaks,("PRIVATE_OUTBOUND_LEAK",phase,call["kind"],msg.get("role"),leaks)
  assert call["kind"]!="automatic_fold",("PRIVATE_AUTOFOLD",phase)
 if pathlib.Path("m426-private-prefix.json").exists():
  before=json.loads(pathlib.Path("m426-private-prefix.json").read_text())
  c=current()
  assert c["id"]==before["id"] and c["turns"][:len(before["turns"])]==before["turns"],"old on-screen turns changed"
  assert c["summary"]==before["summary"] and c["folded"]==before["folded"],"old summary changed"
  assert all(d in c["deeds"] for d in before["deeds"]),"old action receipt changed"
  assert c.get("fold_private") is True
 log({"phase":"privacy_wire_"+phase,"complete_provider_calls":len(provider()),"leak_count":0})

log({"phase":phase,"pass":True})
print("PASS",phase)
