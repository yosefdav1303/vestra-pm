import http.server,json,os,time,pathlib
release=pathlib.Path(os.environ["VESTRA_QA_FORK_RELEASE"])
class H(http.server.BaseHTTPRequestHandler):
    def send(self,data):
        body=json.dumps(data).encode();self.send_response(200);self.send_header("content-type","application/json");self.send_header("content-length",str(len(body)));self.end_headers();self.wfile.write(body)
    def do_GET(self):self.send({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers["content-length"])))
        prompt=json.dumps(data.get("messages",[]))
        old="fork-pending.xlsx" in prompt;before="fork-before-enable.xlsx" in prompt
        if "fork-inflight.xlsx" in prompt:kind="inflight";answer="SYNTHETIC_FORK_SOURCE_INFLIGHT"
        elif "fork-fresh.xlsx" in prompt:kind="fresh";answer="SYNTHETIC_FORK_FRESH_REPORT"
        elif "UAT Fork P" in prompt and not old and not before:kind="historical";answer="SYNTHETIC_FORK_HISTORICAL_REPORT"
        else:kind="unexpected";answer="SYNTHETIC_FORK_UNEXPECTED_REPORT"
        print(json.dumps({"kind":kind,"model":data.get("model"),"old":old,"before":before}),flush=True)
        if kind=="inflight":
            end=time.monotonic()+100
            while not release.exists() and time.monotonic()<end:time.sleep(.1)
            print(json.dumps({"kind":"source-done","released":release.exists()}),flush=True)
        try:self.send({"choices":[{"message":{"content":answer}}],"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20},"prompt_eval_count":13,"eval_count":7})
        except (BrokenPipeError,ConnectionResetError):pass
    def log_message(self,*args):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
