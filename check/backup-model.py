"""A synthetic localhost-only provider; no real API, secret or external network."""
import http.server,json,pathlib
class Handler(http.server.BaseHTTPRequestHandler):
    def reply(self,body):
        data=json.dumps(body).encode()
        self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
    def do_GET(self):self.reply({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        words=data.get("messages",[])[-1]["content"].strip()
        # The provider user message also contains the synthetic conversation history.
        # Match only the final current question, never a prior quoted user turn.
        if words.endswith("Write a poem about rain after backup restore"):response="QA STREAM RESTORED ACTIVE RESPONSE"
        elif words.endswith("Summarize vendor meeting after backup restore"):response="QA STREAM RESTORED PAUSED RESPONSE"
        else:response="QA UNEXPECTED REQUEST"
        with pathlib.Path("backup-model.jsonl").open("a",encoding="utf-8") as log:log.write(json.dumps({"messages":data.get("messages",[]),"model":data.get("model"),"response":response})+"\n")
        self.reply({"choices":[{"message":{"content":response}}]})
http.server.ThreadingHTTPServer(("127.0.0.1",11434),Handler).serve_forever()
