import http.server,json
class H(http.server.BaseHTTPRequestHandler):
    def send(self,data):
        body=json.dumps(data).encode();self.send_response(200);self.send_header('content-type','application/json');self.send_header('content-length',str(len(body)));self.end_headers();self.wfile.write(body)
    def do_GET(self):self.send({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers['content-length'])))
        body=json.dumps(data)
        print(json.dumps({"model":data.get("model"),"rule":"Always use exactly 3 bullets" in body}),flush=True)
        self.send({"choices":[{"message":{"content":"- SYNTHETIC_ROUTINE_SOURCE one\n- SYNTHETIC_ROUTINE_SOURCE two\n- SYNTHETIC_ROUTINE_SOURCE three"}}],"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20}})
    def log_message(self,*args):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()

