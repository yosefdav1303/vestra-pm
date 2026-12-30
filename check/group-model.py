"""Disposable localhost synthetic provider. No real credentials or network."""
import http.server,json,pathlib,time,select,socket,threading
lock=threading.Lock()
def log(row):
    with lock,pathlib.Path("group-model.jsonl").open("a",encoding="utf-8") as f:f.write(json.dumps(row,ensure_ascii=False)+"\n")
def ms():return time.time_ns()//1_000_000
def hand(bot,task):
    return "Synthetic visible group answer.\n```group-handoff\n"+json.dumps({"bot":bot,"task":task})+"\n```"
def action(kind,title,body=None):
    item={"kind":kind,"title":title}
    if body is not None:item["body"]=body
    return "Synthetic workspace proposal.\n```group-workspace\n"+json.dumps(item)+"\n```"
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args):pass
    def reply(self,body):
        data=json.dumps(body).encode();self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
    def do_GET(self):self.reply({"models":[{"name":x} for x in ["leader","two","three","four"]],"data":[{"id":x} for x in ["leader","two","three","four"]]})
    def do_POST(self):
        body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        messages=body.get("messages",[]);prompt=messages[-1]["content"]
        log({"event":"request","ms":ms(),"model":body.get("model"),"messages":messages,"prompt":prompt})
        if prompt in ("DELAY_STOP","DELAY_RESTART"):
            self.connection.setblocking(False);deadline=time.monotonic()+30
            while time.monotonic()<deadline:
                try:
                    ready,_,_=select.select([self.connection],[],[],.02)
                    if ready and self.connection.recv(1,socket.MSG_PEEK)==b"":
                        log({"event":"disconnect","ms":ms(),"prompt":prompt});return
                except (ConnectionResetError,ConnectionAbortedError,BrokenPipeError,OSError):
                    log({"event":"disconnect","ms":ms(),"prompt":prompt});return
            log({"event":"timeout","ms":ms(),"prompt":prompt});return
        response={"ROOTPIN_LEGACY":action("create_task","ROOTPIN legacy task"),"ROOTPIN_SOURCE":action("create_task","ROOTPIN source task"),"ROOTPIN_PENDING":action("create_task","ROOTPIN pending task"),"ROOTPIN_FORK":action("create_task","ROOTPIN fork task"),"C06_TASK":action("create_task","C06 exact task"),"C06_NOTE":action("create_note","C06 exact note","Exact line one\nExact line two"),"C06_REJECT":action("create_task","C06 rejected"),"C06_STOP":action("create_task","C06 stopped"),"C06_DISJOINT":hand(22,"C06_DISJOINT_CHILD"),"C06_DISJOINT_CHILD":action("create_task","C06 disjoint"),"C06_OFF":action("create_task","C06 off"),"C06_BAD":action("delete_task","C06 bad"),"C06_STALE":action("create_task","C06 stale"),"C06_PENDING":action("create_task","C06 pending"),"GROUP_START":hand(21,"GROUP_HOP_ONE"),"GROUP_HOP_ONE":hand(22,"GROUP_HOP_TWO"),"GROUP_HOP_TWO":hand(23,"GROUP_HOP_THREE"),"GROUP_HOP_THREE":hand(0,"GROUP_CONTINUE"),"GROUP_CONTINUE":"Synthetic continued result."}.get(prompt,"Synthetic unexpected prompt")
        log({"event":"answer","ms":ms(),"prompt":prompt,"response":response})
        self.reply({"choices":[{"message":{"content":response}}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})
http.server.ThreadingHTTPServer(("127.0.0.1",11434),Handler).serve_forever()
