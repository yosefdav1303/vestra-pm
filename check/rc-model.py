"""Local synthetic model. Never prints or persists request bodies."""
import http.server,json,time,pathlib
PROMPTS=['Tell me one fact about birds','Tell me one fact about fish']
REPLIES=['Birds have feathers. RC synthetic reply one.','Fish have gills. RC synthetic reply two.']
def fail(stage):
    pathlib.Path('rc-model-error.txt').write_text('Synthetic request rejected at '+stage+' (body withheld).')
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*_):pass
    def out(self,obj,status=200):
        data=json.dumps(obj).encode();self.send_response(status);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
    def do_GET(self):
        if self.path=='/api/tags':self.out({'models':[{'name':'rc-fake','model':'rc-fake'}]})
        else:self.out({'error':'Unknown route'},404)
    def do_POST(self):
        stage='request-json'
        try:
            body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            compact=json.dumps(body)
            markers=('RC_PRIVATE_OLD_MAIN_','RC_PRIVATE_OTHER_','RC_PRIVATE_ARCHIVE_MAIN','RC_PRIVATE_ARCHIVE_OTHER','RC_PRIVATE_FILE_CONTENT','RC_PRIVATE_NOTE_CONTENT','RC_PRIVATE_NOTE_VERSION','RC_PRIVATE_PROJECT_DETAIL','RC_PRIVATE_TASK_BODY','RC_PRIVATE_BOT_INSTRUCTIONS')
            report={'historical_marker_categories':[n for n in markers if n in compact],
                    'any_private_marker':'RC_PRIVATE_' in compact,
                    'vault_marker':'RC_SYNTHETIC_VAULT_MARKER' in compact,
                    'old_filename':'rc-history.xlsx' in compact,
                    'known_route':self.path=='/v1/chat/completions','known_model':body.get('model')=='rc-fake',
                    'has_authorization':bool(self.headers.get('Authorization')),
                    'roles':[x.get('role') if x.get('role') in ('user','system','assistant','tool') else 'other' for x in body.get('messages',[]) if isinstance(x,dict)]}
            users=[x.get('content') for x in body.get('messages',[]) if isinstance(x,dict) and x.get('role')=='user']
            current=users[-1] if users else None
            report['known_current_prompt']=[i for i,p in enumerate(PROMPTS) if isinstance(current,str) and p in current]
            with pathlib.Path('rc-model-classification.jsonl').open('a') as f:f.write(json.dumps(report)+'\n')
            stage='protected-context'
            assert not any(m in compact for m in ('RC_PRIVATE_','RC_SYNTHETIC_VAULT_MARKER','rc-history.xlsx'))
            stage='route-or-model'
            assert self.path=='/v1/chat/completions' and body['model']=='rc-fake'
            stage='current-user-message'
            assert isinstance(current,str)
            i=next(i for i,p in reversed(list(enumerate(PROMPTS))) if p in current)
            stage='gate-or-response'
            with pathlib.Path('rc-model-wire.jsonl').open('a') as f:f.write(json.dumps({'prompt':PROMPTS[i]})+'\n')
            if i==0:
                end=time.monotonic()+45
                while not pathlib.Path('rc-release-first.txt').exists() and time.monotonic()<end:time.sleep(.1)
                assert pathlib.Path('rc-release-first.txt').exists()
            self.out({'id':'synthetic-rc','object':'chat.completion','model':'rc-fake','choices':[{'index':0,'message':{'role':'assistant','content':REPLIES[i]},'finish_reason':'stop'}],'usage':{'prompt_tokens':13,'completion_tokens':7,'total_tokens':20}})
        except Exception:
            fail(stage);self.out({'error':'Synthetic oracle failure'},400)
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),H)
pathlib.Path('rc-model-port.txt').write_text(str(server.server_port))
server.serve_forever()
