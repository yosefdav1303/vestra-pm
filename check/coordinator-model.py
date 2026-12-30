"""Synthetic loopback provider: no network outside localhost or real data."""
import http.server,json,time,pathlib
PARTS={'QA Alpha':'Alpha completed: synthetic evidence A.','QA Beta':'Beta completed: synthetic evidence B.'}
def block(*orders):return '```vestra\n'+'\n'.join(json.dumps(x) for x in orders)+'\n```'
class H(http.server.BaseHTTPRequestHandler):
 def say(self,data):
  body=json.dumps(data).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
 def do_GET(self):self.say({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
 def do_POST(self):
  msgs=json.loads(self.rfile.read(int(self.headers["Content-Length"])))["messages"]
  system=msgs[0]["content"]; prompt=msgs[-1]["content"]
  if "All delegated parts are back." in system:
   assert all(v in prompt for v in PARTS.values()),"both helper results required"
   print("combining",flush=True)
   deadline=time.monotonic()+90
   while not pathlib.Path("release-combination").exists():
    if time.monotonic()>deadline:raise TimeoutError("test did not release synthesis")
    time.sleep(.1)
   # Deliberately invalid final response: the existing helper gets another order.
   print("released-loop",flush=True)
   text=block({"do":"hand","bot":"QA Alpha","task":"Repeat synthetic work"})
  elif any(f"You are {name}," in system for name in PARTS):
   name=next(n for n in PARTS if f"You are {n}," in system);print("helper-"+name,flush=True);text=PARTS[name]
  elif prompt.strip().endswith("Summarize this synthetic example with QA Alpha and QA Beta"):
   print("coordinator",flush=True);text=block(*({"do":"hand","bot":n,"task":"Return synthetic evidence"} for n in PARTS))
  else:
   print("UNEXPECTED_PROVIDER_CALL",flush=True);text="Unplanned request."
  self.say({"choices":[{"message":{"content":text}}],"usage":{"total_tokens":9}})
 def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
