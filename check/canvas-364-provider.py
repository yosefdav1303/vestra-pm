from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
import json
class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def output(self,v):
        b=json.dumps(v).encode()
        self.send_response(200); self.send_header("Content-Type","application/json")
        self.send_header("Content-Length",str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self): self.output({"models":[{"name":"fake","model":"fake"}]})
    def do_POST(self):
        n=int(self.headers.get("Content-Length","0"));self.rfile.read(min(n,1024*1024))
        if self.path in ("/api/chat","/api/generate"):
            print("MODEL_CALL "+self.path,flush=True)
        self.output({"model":"fake","message":{"role":"assistant","content":"UNEXPECTED_SYNTHETIC_CALL"},"response":"UNEXPECTED_SYNTHETIC_CALL","done":True})
ThreadingHTTPServer(("127.0.0.1",11434),Handler).serve_forever()
