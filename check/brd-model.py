"""Local scripted two-helper BRD; no network service or real data."""
import http.server,json,time,threading
lock=threading.Lock()
def log(row):
    with lock:
        with open("brd-provider.jsonl","a",encoding="utf-8") as f:f.write(json.dumps(row)+"\n")
def block(order): return "~~~vestra\n"+json.dumps(order)+"\n~~~"
BODY="# BRD synthetic\n\n## Requirements\n- R-01 Record synthetic orders.\n- R-02 Validate synthetic inventory.\n\n## Evidence\n[Fixture source](https://example.invalid/fixture)\n\n## Gaps\nCoverage and regulatory facts require review."
class H(http.server.BaseHTTPRequestHandler):
    def say(self,code,data):
        body=json.dumps(data).encode();self.send_response(code);self.send_header("content-type","application/json");self.send_header("content-length",str(len(body)));self.end_headers();self.wfile.write(body)
    def do_GET(self):self.say(200,{"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        p=json.loads(self.rfile.read(int(self.headers["content-length"])))
        turns=p.get("messages",[])
        last=str(turns[-1].get("content","")).strip()
        system=" ".join(str(t.get("content","")) for t in turns if t.get("role")=="system")
        if "You are UAT Analyst," in system:
            case="ANALYST";said="UAT_HELPER_ANALYST: R-01 Record synthetic orders; R-02 Validate synthetic inventory.";delay=1
        elif "You are UAT Research," in system:
            case="RESEARCH";said="UAT_HELPER_RESEARCH: The synthetic source needs independent review. [Fixture source](https://example.invalid/fixture).";delay=1
        elif last.endswith("Buat BRD untuk project Launch UAT_CANCEL"):
            case="CANCEL";said="Sudah saya simpan.\n"+block({"do":"note","title":"UAT canceled BRD","project":"Launch","body":"# Canceled draft\n\nR-03 Synthetic requirement"});delay=42
        elif last.endswith("iya"):
            case="UNEXPECTED_YES";said=block({"do":"note","title":"UNAUTHORIZED queued yes","project":"Launch","body":"Wrong"});delay=1
        elif "UAT_HELPER_ANALYST" in last and "UAT_HELPER_RESEARCH" in last:
            case="COMBINE";said="Sudah disimpan di project Launch dan mencakup 75 kebutuhan.\n"+block({"do":"note","title":"UAT synthetic BRD","project":"Launch","body":BODY});delay=1
        elif last.endswith("oke suruh"):
            case="DELEGATE";said="~~~vestra\n"+json.dumps({"do":"hand","bot":"UAT Analyst","task":"Susun kebutuhan sintetis"})+"\n"+json.dumps({"do":"hand","bot":"UAT Research","task":"Ringkas materi sumber sintetis"})+"\n~~~";delay=1
        else:
            case="OTHER";said="Unexpected synthetic request.";delay=0
        log({"case":case,"last":last,"response":said,"delay":delay})
        time.sleep(delay);self.say(200,{"choices":[{"message":{"content":said}}],"usage":{"total_tokens":9}})
    def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
