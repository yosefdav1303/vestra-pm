"""Local synthetic provider; expected request classes only, no live accounts or external data."""
import http.server,json,time,threading,re
lock=threading.Lock()
excel_calls=0
class H(http.server.BaseHTTPRequestHandler):
 def say(self,data):
  body=json.dumps(data).encode()
  try:
   self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
  except (BrokenPipeError,ConnectionResetError,ConnectionAbortedError):pass
 def do_GET(self):self.say({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
 def do_POST(self):
  global excel_calls
  turns=json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
  system=turns[0]["content"];last=turns[-1]["content"];delay=0
  if "You keep the memory of a chat between" in system:
   kind="automatic_fold";text="Unexpected private automatic fold. No action."
  elif re.search(r"M426_FOLD_PADDING_\d+",last):
   kind="padding";n=re.search(r"M426_FOLD_PADDING_(\d+)",last).group(1);text="M426_PADDING_ACK_"+n+" Synthetic unrelated answer."
  elif "M426_FINAL_UNRELATED" in last:
   kind="final_unrelated";text="M426_FINAL_ACK Synthetic fictional bird answer."
  elif "HOST AUTHORIZATION" in system:
   if "Z2" in last:
    kind="excel_formula";ops=[{"type":"set_cell","sheet":"Penjualan_Bulanan","cell":"Z2","value":"=SUM(B2:B31)"}]
   else:
    with lock:excel_calls+=1;n=excel_calls
    kind="excel_scope_invalid" if n==1 else "excel_exact"
    ops=[{"type":"set_cell","sheet":"Data","cell":"E5","value":"=B5-C5"},{"type":"set_cell","sheet":"Data","cell":"F7","value":"=E7-D7"}]
    if n==1:ops.append({"type":"set_cell","sheet":"Data","cell":"A8","value":"UNAUTHORIZED ROW"})
   text=json.dumps({"operations":ops})
  elif "single local calculation operation" in system:
   kind="calc_plan"
   text=json.dumps({"op":"sum","column":"Revenue","sheet":"Data","range":"A2:A3"})
  elif "You write documents for Vestra" in system and "Create a plain editable Word document" in last:
   kind="shaped_caution";text="# Synthetic stopped Word draft\nNo verified estimates.";delay=25
  elif "Describe the attached workbook column headings and data limitations. Read only." in last:
   kind="ordinary_caution";text="Synthetic read-only description. Earlier fictional estimates and formula caches are unverified. No calculations or changes performed."
  elif "What was the fictional old estimate in this example?" in last:
   kind="legacy_seed";text="LEGACY_QA_ESTIMATE_999 is an earlier unverified assistant estimate."
  else:
   kind="unexpected";text="Unexpected synthetic request. No action."
  with lock:
   with open("m1-provider.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"kind":kind,"system":system,"input":last,"response":text,"messages":turns})+"\n")
  if delay:time.sleep(delay)
  self.say({"choices":[{"message":{"content":text}}],"usage":{"total_tokens":9}})
 def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
