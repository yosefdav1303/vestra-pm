"""Existing custom author route fixture. Production reviewer must refuse this route."""
import http.server,json
class H(http.server.BaseHTTPRequestHandler):
 def say(self,data):
  body=json.dumps(data).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
 def do_GET(self):self.say({"models":[{"name":"author"}],"data":[{"id":"author"}]})
 def do_POST(self):
  payload=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
  prompt=payload["messages"][-1]["content"].strip()
  assert payload["model"]=="author",payload["model"]
  if any(prompt.endswith(s) for s in ["Summarize vendor meeting","Summarize planning meeting","Summarize project meeting"]):
    print("author-request",flush=True);text="- First source item\n- Second source item"
  elif any(prompt.endswith(s) for s in ["always use exactly 3 bullets","always write exactly 3 bullets","from now on use exactly 3 bullets"]):
    print("author-correction",flush=True);text="- First source item\n- Second source item\n- Third source item"
  else:
    print("UNEXPECTED_PROVIDER_CALL",flush=True);text="Unplanned request."
  self.say({"model":"author","choices":[{"message":{"content":text},"finish_reason":"stop"}],"prompt_eval_count":40,"eval_count":10})
 def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
