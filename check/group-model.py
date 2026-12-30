"""Disposable localhost synthetic provider. No real credentials or network."""
import http.server,json,pathlib,time,select,socket,threading
lock=threading.Lock()
def log(row):
    with lock,pathlib.Path("group-model.jsonl").open("a",encoding="utf-8") as f:f.write(json.dumps(row,ensure_ascii=False)+"\n")
def ms():return time.time_ns()//1_000_000
def hand(bot,task):
    return "Synthetic visible group answer.\n```group-handoff\n"+json.dumps({"bot":bot,"task":task})+"\n```"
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
        response={"GROUP_START":hand(21,"GROUP_HOP_ONE"),"GROUP_HOP_ONE":hand(22,"GROUP_HOP_TWO"),"GROUP_HOP_TWO":hand(23,"GROUP_HOP_THREE"),"GROUP_HOP_THREE":hand(0,"GROUP_CONTINUE"),"GROUP_CONTINUE":"Synthetic continued result."}.get(prompt,"Synthetic unexpected prompt")
        log({"event":"answer","ms":ms(),"prompt":prompt,"response":response})
        self.reply({"choices":[{"message":{"content":response}}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})
http.server.ThreadingHTTPServer(("127.0.0.1",11434),Handler).serve_forever()
