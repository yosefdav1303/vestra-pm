import datetime,http.server,json,time
class H(http.server.BaseHTTPRequestHandler):
    def get(self):
        return None
    def send(self, data):
        body=json.dumps(data).encode()
        self.send_response(200);self.send_header('content-type','application/json');self.send_header('content-length',str(len(body)));self.end_headers();self.wfile.write(body)
    def do_GET(self):
        self.send({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
    def do_POST(self):
        req=json.loads(self.rfile.read(int(self.headers['content-length'])))
        turns=req.get('messages',[])
        last=turns[-1]['content']
        low=last.lower()
        for suffix in ('a','b'):
            if low.strip().endswith('create synthetic event '+suffix):
                when=datetime.datetime.now()+datetime.timedelta(days=1)
                order={"do":"routine","title":"UAT Event "+suffix.upper(),"topics":["UAT Event "+suffix.upper()],"date":when.strftime('%Y-%m-%d'),"time":when.strftime('%H:%M'),"workspace":False}
                self.send({"choices":[{"message":{"content":"Confirm the routine.\n```vestra\n"+json.dumps(order)+"\n```"}}],"usage":{"total_tokens":9}})
                return
        print(json.dumps({"kind":"report","model":req.get("model"),"a":"UAT Event A" in last,"b":"UAT Event B" in last,"one":"batch-one.xlsx" in last,"two":"batch-two.xlsx" in last,"cap":"cap-restart.xlsx" in last,"late":"late-completion.xlsx" in last}),flush=True)
        if "late-completion.xlsx" in last:
            time.sleep(25)
            print(json.dumps({"kind":"late-done"}),flush=True)
        else:
            time.sleep(5)
        self.send({"choices":[{"message":{"content":"Synthetic event report"}}],"usage":{"total_tokens":9}})
    def log_message(self,*args):pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
