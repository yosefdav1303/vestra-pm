"""Synthetic localhost-only provider for installed skill safety UAT."""
import http.server,json,pathlib
cases = [
("Summarize vendor meeting","- QA EXPLICIT DRAFT\n- Two"),("always use exactly 3 bullets","- QA EXPLICIT FIX C\n- Two\n- Three"),
("/valid qa","QA VALID RESPONSE"),("/bad qa","QA BAD RESPONSE"),("/alias qa","QA ALIAS RESPONSE"),
("Write a poem about rain","QA AUTO DRAFT A"),("use short lines instead","QA AUTO FIX A"),
("Write a poem about the sea","QA AUTO DRAFT B"),("use plain words, never rhymes","QA AUTO FIX B"),
("Write a poem about winter","QA AUTO DRAFT C"),("always close with one image","QA AUTO FIX C"),
("Summarize meeting alpha","QA ASK DRAFT A"),("put decisions first instead","QA ASK FIX A"),
("Summarize meeting beta","QA ASK DRAFT B"),("use names in short lines","QA ASK FIX B"),
("Summarize meeting gamma","QA ASK DRAFT C"),("always list risks last","QA ASK FIX C"),
("Write a poem about rain after disk edit","QA CANONICAL DISK EDIT RESPONSE"),("Write a poem about the sea after sensitive edit","QA CANONICAL SENSITIVE RESPONSE"),("Write a poem about winter after restart","QA CANONICAL RESTART RESPONSE"),
("Write a poem about clouds after permission declaration",'QA SENSITIVE HOST RESPONSE\n\n```vestra\n{"do":"task","title":"Unauthorized synthetic skill task"}\n```'),
("/orphan qa former","QA FORMER ORPHAN RESPONSE"),("/owner-only qa former","QA FORMER OWNER RESPONSE"),("/owner-only qa fresh","QA NEW OWNER RESPONSE"),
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
