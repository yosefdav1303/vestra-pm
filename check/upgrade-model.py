"""Synthetic localhost model. Never use real credentials or browse."""
import http.server,json,time,pathlib,re,threading
lock=threading.Lock()
counts={}
MARK="SYNTHETIC_HELPER_ATTACHMENT_47"
def log(row):
    with lock:
        with open("delegation.jsonl","a",encoding="utf-8") as f: f.write(json.dumps(row)+"\n")
class H(http.server.BaseHTTPRequestHandler):
    def say(self, code,data):
        body=json.dumps(data).encode()
        self.send_response(code);self.send_header("content-type","application/json");self.send_header("content-length",str(len(body)));self.end_headers()
        self.wfile.write(body)
    def do_GET(self):
        self.say(200,{"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        payload=json.loads(self.rfile.read(int(self.headers["content-length"])))
        turns=payload.get("messages",[])
        last=str(turns[-1].get("content","")).strip()
        system=" ".join(str(t.get("content","")) for t in turns if t.get("role")=="system")
        role="helper" if "You are Upgrade QA Bot," in system else "main"
        suffixes={"uat queue first pelan pelan":("queue_first","UAT_QUEUE_FIRST_OK",65),"uat queue second":("queue_second","UAT_QUEUE_SECOND_OK",2),"uat queue third":("queue_third","UAT_QUEUE_THIRD_OK",2),"uat queue approval pelan pelan":("queue_approval","UAT_APPROVAL Apakah kamu setuju?",40)}
        q=next((v for k,v in suffixes.items() if last.endswith(k)),None)
        if q:
            kind,said,delay=q
            log({"case":kind,"role":role,"marker":MARK in json.dumps(payload),"offered":'"do":"hand"' in system})
            time.sleep(delay)
        else:
            seen=re.findall(r"UAT_HAND_(DEFAULT_RESTART|DEFAULT|AUTO|OFF|ASK_CANCEL|ASK_YES)",last)
            if not seen:
                with lock: case=counts.get("latest","NONE")
            else: case=seen[-1]
            with lock:
                counts["latest"]=case
                key=(case,role);counts[key]=counts.get(key,0)+1;number=counts[key]
            log({"case":case,"role":role,"number":number,"marker":MARK in json.dumps(payload),"offered":'"do":"hand"' in system})
            if role=="helper":
                said="UAT_HELPER_RESULT_"+case
            elif case=="OFF" or number>1 or case=="NONE":
                said="UAT_HAND_FINAL_"+case
            else:
                said='```vestra\n'+json.dumps({"do":"hand","bot":"Upgrade QA Bot","task":"Review the attached synthetic marker for UAT_HAND_"+case})+'\n```'
            time.sleep(1)
        self.say(200,{"choices":[{"message":{"content":said}}],"usage":{"total_tokens":9}})
    def log_message(self,*a):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
