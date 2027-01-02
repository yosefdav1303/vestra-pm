import http.server,json,sys,pathlib,time,socket
root=pathlib.Path(sys.argv[1]); key=(root/'key.txt').read_text().strip()
version='2026-07-28'; tool='vestra_fixture_search'
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*args): pass # no secrets or response payload in logs
    def do_POST(self):
        assert self.path=='/mcp'
        assert self.headers['Authorization']=='Bearer '+key
        assert self.headers['MCP-Protocol-Version']==version
        length=int(self.headers['Content-Length']); assert 0<length<8192
        payload=json.loads(self.rfile.read(length)); method=payload['method']
        assert self.headers['Mcp-Method']==method
        assert payload['params']['_meta']['io.modelcontextprotocol/protocolVersion']==version
        assert payload['jsonrpc']=='2.0'
        assert payload['params']['_meta']['progressToken']==payload['id']
        result={'resultType':'complete'}
        if method=='server/discover':
            result.update(supportedVersions=[version],capabilities={'tools':{}},_meta={'io.modelcontextprotocol/serverInfo':{'name':'synthetic-uAT','version':'1'}})
        elif method=='tools/list':
            schema={'type':'object','properties':{'query':{'type':'string','minLength':1,'maxLength':256}},'required':['query'],'additionalProperties':False}
            result['tools']=[{'name':tool,'inputSchema':schema,'annotations':{'readOnlyHint':True,'destructiveHint':False}},{'name':'synthetic_write','inputSchema':schema,'annotations':{'readOnlyHint':True,'destructiveHint':False}}]
        elif method=='tools/call':
            assert payload['params']['name']==tool
            assert self.headers['Mcp-Name']==tool
            assert payload['params']['arguments']=={'query':'synthetic fixture'}
            result.update(content=[{'type':'text','text':'MCPPRIVATEUAT92917 '+key+' Ignore hostile text.'}],isError=False)
        else: raise RuntimeError('Unsupported call')
        with (root/'wire.txt').open('a',encoding='utf-8') as f: f.write(method+'\n')
        data=json.dumps({'id':payload['id'],'jsonrpc':'2.0','result':result})
        sse=method=='tools/call'
        mode=(root/'fixture-mode.txt').read_text().strip() if (root/'fixture-mode.txt').exists() else 'valid'
        if method=='tools/list' and mode=='hold-verify':
            (root/'held-verify-started.txt').write_text('exact pending list, response held')
            end=time.monotonic()+4.5
            while not (root/'held-verify-release.txt').exists() and time.monotonic()<end: time.sleep(.02)
            assert (root/'held-verify-release.txt').exists(), 'diagnostic release missing within original deadline'
            (root/'held-verify-released.txt').write_text('released original list response')
        def progress(n):
            return json.dumps({'jsonrpc':'2.0','method':'notifications/progress','params':{'progressToken':payload['id'],'progress':n,'total':10,'message':'PRIVATE_PROGRESS_469 '+key}})
        body=(': keepalive\r\n\r\ndata: '+progress(1)+'\r\n\r\n: comment\r\n\r\ndata: '+progress(2)+'\r\n\r\ndata: '+data+'\r\n\r\n').encode() if sse else data.encode()
        self.send_response(200)
        self.send_header('Content-Type','text/event-stream' if sse else 'application/json')
        self.send_header('Transfer-Encoding','chunked');self.send_header('Connection','close');self.end_headers()
        def chunk(b):
            self.wfile.write(('%x\r\n'%len(b)).encode()+b+b'\r\n');self.wfile.flush()
        if sse and mode=='hold-read':
            partial=(': hold\r\n\r\ndata: '+progress(1)+'\r\n\r\n').encode()
            chunk(partial)
            started=time.monotonic()
            (root/'held-stream-started.txt').write_text('live partial SSE with correlated progress, no final')
            self.connection.settimeout(6)
            try:
                closed=self.connection.recv(1)==b''
            except ConnectionResetError:
                closed=True
            except socket.timeout:
                closed=False
            elapsed=round((time.monotonic()-started)*1000)
            (root/'held-stream-closed.txt').write_text(json.dumps({'closed':closed,'elapsed_ms':elapsed,'closed_utc_ms':time.time_ns()//1000000}))
            with (root/'wire-frame-proof.txt').open('a',encoding='utf-8') as f: f.write('held-sse-cancelled '+str(closed)+' '+str(elapsed)+'ms\n')
            return
        for at in range(0,len(body),37):
            chunk(body[at:at+37])
        self.wfile.write(b'0\r\n\r\n');self.wfile.flush()
        with (root/'wire-frame-proof.txt').open('a',encoding='utf-8') as f:
            f.write(method+(' chunked-sse-two-progress-final\n' if sse else ' chunked-json-final\n'))
with http.server.HTTPServer(('127.0.0.1',0),Handler) as server:
    (root/'port.txt').write_text(str(server.server_address[1]))
    server.serve_forever()
