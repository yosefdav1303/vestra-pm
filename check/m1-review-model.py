"""Local deterministic provider for synthetic installed M1 UAT only."""
import http.server,json
class H(http.server.BaseHTTPRequestHandler):
 def say(self,data):
  body=json.dumps(data).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
 def do_GET(self):self.say({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
 def do_POST(self):
  turns=json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
  system=turns[0]["content"];last=turns[-1]["content"]
  if "HOST AUTHORIZATION" in system:
   kind="excel";text=json.dumps({"operations":[{"type":"set_cell","sheet":"Penjualan_Bulanan","cell":"Z2","value":"=SUM(B2:B31)"}] if "Z2" in last else [{"type":"set_cell","sheet":"Data","cell":"E5","value":"=B5-C5"},{"type":"set_cell","sheet":"Data","cell":"F7","value":"=E7-D7"}]})
  elif "single local calculation operation" in system:
   kind="calc_plan";assert "123456789" not in last,"raw cells exposed to planner"
   text=json.dumps({"op":"sum","column":"Revenue","sheet":"Data","range":"A2:A3"})
  elif "presentation draft" in system:
   kind="presentation";text="# Synthetic proposal\n## Scope\n- One branch."
  else:
   kind="unexpected";text="Synthetic provider received an unexpected route."
  with open("m1-provider.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"kind":kind,"system":system,"input":last})+"\n")
  self.say({"choices":[{"message":{"content":text}}],"usage":{"total_tokens":9}})
 def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
