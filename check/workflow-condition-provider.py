from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
import hashlib, json, pathlib, threading, time
lock=threading.Lock()
class Handler(BaseHTTPRequestHandler):
    def log_message(self,*_):pass
    def output(self,x,status=200):
        b=json.dumps(x).encode()
        self.send_response(status);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(b)));self.end_headers()
        try:self.wfile.write(b)
        except (BrokenPipeError,ConnectionResetError):pass
    def do_GET(self):self.output({"models":[{"name":"workflow-fake","model":"workflow-fake"}]})
    def do_POST(self):
        n=int(self.headers.get("Content-Length","0"));b=self.rfile.read(min(n,1024*1024))
        request=json.loads(b)
        with lock:
            p=pathlib.Path("workflow-model.jsonl")
            ordinal=len(p.read_text(encoding="utf-8").splitlines())+1 if p.exists() else 1
            with p.open("a",encoding="utf-8") as f:f.write(json.dumps({"ordinal":ordinal,"path":self.path,"request":request})+"\n")
        if self.path!="/v1/chat/completions":self.output({"error":"Unexpected synthetic route"},400);return
        mode=pathlib.Path("workflow-mode.txt")
        if mode.exists() and mode.read_text().strip()=="delay":time.sleep(8)
        body="MATCH branch" if mode.read_text().strip()=="Yes" else "other branch"
        if "exact Excel table contract" in request["messages"][0]["content"]:
            rows=[["=1+1",12]] if mode.exists() and mode.read_text().strip()=="invalid" else [[body,12],["adjustment",-3]]
            body=json.dumps({"headers":["Item","Qty"],"rows":rows},separators=(",",":"))
        self.output({"model":"workflow-fake","choices":[{"message":{"content":body},"finish_reason":"stop"}],"prompt_eval_count":13,"eval_count":7})
ThreadingHTTPServer(("127.0.0.1",11434),Handler).serve_forever()
