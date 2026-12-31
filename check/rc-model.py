"""Local synthetic model. Never prints or persists request bodies."""
import http.server,json,time,pathlib
PROMPTS=['Tell me one fact about birds','Tell me one fact about fish']
REPLIES=['Birds have feathers. RC synthetic reply one.','Fish have gills. RC synthetic reply two.']
def fail():
    pathlib.Path('rc-model-error.txt').write_text('Unexpected route, prompt or protected context (body withheld).')
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*_):pass
    def out(self,obj,status=200):
        data=json.dumps(obj).encode();self.send_response(status);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
    def do_GET(self):
        if self.path=='/api/tags':self.out({'models':[{'name':'rc-fake','model':'rc-fake'}]})
        else:self.out({'error':'Unknown route'},404)
    def do_POST(self):
        try:
            body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            compact=json.dumps(body)
            assert not any(m in compact for m in ('RC_PRIVATE_','RC_SYNTHETIC_VAULT_MARKER','rc-history.xlsx'))
            assert self.path=='/v1/chat/completions' and body['model']=='rc-fake'
            current=[m['content'] for m in body['messages'] if m['role']=='user'][-1]
            assert isinstance(current,str)
            i=next(i for i,p in reversed(list(enumerate(PROMPTS))) if p in current)
            with pathlib.Path('rc-model-wire.jsonl').open('a') as f:f.write(json.dumps({'prompt':PROMPTS[i]})+'\n')
            if i==0:
                end=time.monotonic()+45
                while not pathlib.Path('rc-release-first.txt').exists() and time.monotonic()<end:time.sleep(.1)
                assert pathlib.Path('rc-release-first.txt').exists()
            self.out({'id':'synthetic-rc','object':'chat.completion','model':'rc-fake','choices':[{'index':0,'message':{'role':'assistant','content':REPLIES[i]},'finish_reason':'stop'}],'usage':{'prompt_tokens':13,'completion_tokens':7,'total_tokens':20}})
        except Exception:
            fail();self.out({'error':'Synthetic oracle failure'},400)
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),H)
pathlib.Path('rc-model-port.txt').write_text(str(server.server_port))
server.serve_forever()
