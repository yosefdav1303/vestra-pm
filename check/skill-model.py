"""Synthetic localhost-only provider for installed skill safety UAT."""
import http.server,json,pathlib
cases=[
("Summarize vendor meeting before upgrade","QA LEGACY BEFORE"),
("Summarize vendor meeting after upgrade","QA LEGACY AFTER"),
("Summarize vendor meeting after restart","QA LEGACY RESTART"),
]
class H(http.server.BaseHTTPRequestHandler):
    def send(self,body):
        data=json.dumps(body).encode()
        self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
    def do_GET(self):
        self.send({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        words=data.get("messages",[])[-1].get("content","")
        if not isinstance(words,str): words=json.dumps(words)
        idx,case=max(((words.rfind(a), (a,b)) for a,b in cases),default=(-1,("","QA UNEXPECTED")),key=lambda x:(x[0],len(x[1][0])))
        label,response=case if idx>=0 else ("unexpected","QA UNEXPECTED")
        with pathlib.Path("skill-model.jsonl").open("a",encoding="utf-8") as f:
            f.write(json.dumps({"case":label,"response":response,"model":data.get("model"),"messages":data.get("messages")},ensure_ascii=False)+"\n")
        self.send({"choices":[{"message":{"content":response}}]})
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
