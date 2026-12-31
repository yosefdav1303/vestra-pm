import http.server,json,pathlib,sys
root=pathlib.Path(sys.argv[1])
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*_):pass
    def do_POST(self):
        with (root/'model-wire.txt').open('a') as f:f.write('request\n')
        try:
            raw=self.rfile.read(int(self.headers['Content-Length'])).decode()
            q=json.loads(raw)
            assert self.path=='/v1/chat/completions' and not self.headers.get('Authorization')
            assert q['model']=='synthetic-list' and 'Tell me one fact about birds' in raw and 'PRIVATE_PRIOR_456' not in raw and '/connector github' not in raw and 'ghu_SYNTHETIC' not in raw
            body=json.dumps({'choices':[{'message':{'role':'assistant','content':'Birds have feathers.'},'finish_reason':'stop'}]}).encode()
            self.send_response(200);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(body)));self.end_headers();self.wfile.write(body)
        except Exception:
            print('Synthetic request scope assertion failed',file=sys.stderr,flush=True)
            self.send_error(400)
with http.server.ThreadingHTTPServer(('127.0.0.1',0),H) as server:
    (root/'model-port.txt').write_text(str(server.server_address[1]));server.serve_forever()
