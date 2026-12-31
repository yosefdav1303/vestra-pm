import http.server,json,sys,pathlib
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
        body=(('data: '+data+'\n\n') if sse else data).encode()
        self.send_response(200);self.send_header('Content-Type','text/event-stream' if sse else 'application/json');self.send_header('Content-Length',str(len(body)));self.send_header('Connection','close');self.end_headers();self.wfile.write(body)
with http.server.HTTPServer(('127.0.0.1',0),Handler) as server:
    (root/'port.txt').write_text(str(server.server_address[1]))
    server.serve_forever()
