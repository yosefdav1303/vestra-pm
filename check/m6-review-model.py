import http.server,json
class H(http.server.BaseHTTPRequestHandler):
 def say(self,data):
  b=json.dumps(data).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(b)));self.end_headers();self.wfile.write(b)
 def do_GET(self):self.say({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
 def do_POST(self):
  with open("m1-provider.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"unexpected":True})+"\n")
  self.say({"choices":[{"message":{"content":"Unexpected provider route"}}]})
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
