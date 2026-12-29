"""Synthetic local model; no external services, no user data."""
import http.server,json,time,threading
lock=threading.Lock()
def log(row):
    with lock:
        with open("action-provider.jsonl","a",encoding="utf-8") as f: f.write(json.dumps(row)+"\n")
class H(http.server.BaseHTTPRequestHandler):
    def say(self,code,data):
        body=json.dumps(data).encode()
        self.send_response(code);self.send_header("content-type","application/json");self.send_header("content-length",str(len(body)));self.end_headers();self.wfile.write(body)
    def do_GET(self): self.say(200,{"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        payload=json.loads(self.rfile.read(int(self.headers["content-length"])))
        turns=payload.get("messages",[])
        last=str(turns[-1].get("content","")).strip()
        if last.endswith("Maksimal 120 kata."):
            case="IT"; marker="UAT_IT_REPLY"; delay=1
            order={"do":"task","title":"Staf Finance login aplikasi","priority":"high","due":"2027-01-06 09:00","about":"Staf Finance tidak dapat login aplikasi setelah perubahan SSO"}
        elif last.endswith("Buat task untuk kasus UAT_APPROVE"):
            case="APPROVE";marker="UAT_APPROVE_REPLY";delay=1
            order={"do":"task","title":"UAT exact approval task","priority":"high","about":"synthetic approved details"}
        elif last.endswith("Buat task untuk kasus UAT_CANCEL"):
            case="CANCEL";marker="UAT_CANCEL_REPLY";delay=42
            order={"do":"task","title":"UAT canceled task","priority":"high","about":"synthetic canceled details"}
        elif last.endswith("iya"):
            case="QUEUED_YES";marker="UAT_UNEXPECTED_YES_REPLY";delay=1
            order={"do":"task","title":"UAT unauthorized queued yes","priority":"high"}
        else:
            case="OTHER";marker="UAT_UNEXPECTED_REPLY";order=None;delay=0
        log({"case":case,"last":last,"order":order,"delay":delay})
        time.sleep(delay)
        said=marker + ("\n~~~vestra\n"+json.dumps(order)+"\n~~~" if order else "")
        self.say(200,{"choices":[{"message":{"content":said}}],"usage":{"total_tokens":9}})
    def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
