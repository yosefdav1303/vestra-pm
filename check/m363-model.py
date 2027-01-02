"""Loopback-only synthetic provider; deterministic tests must not call it."""
from http.server import HTTPServer, BaseHTTPRequestHandler
from pathlib import Path
import json
class Model(BaseHTTPRequestHandler):
 def do_POST(self):
  body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
  messages=body.get("messages",[])
  expected=any("M363_COMM_ONLY" in str(x.get("content","")) for x in messages if x.get("role")=="user")
  with open("m1-provider.jsonl","a",encoding="utf8") as f:f.write(json.dumps({"expected":expected,"messages":len(messages)})+"\n")
  text="# M363_SYNTHETIC_REPORT\n\nThis is a fictional local QA process. Start at A, review synthetic input, then finish at B. No external data, task, or file has been changed.\n\n```mermaid\nflowchart TD\n A[Start] --> B[End]\n```" if expected else "Unexpected synthetic request; no action."
  raw=json.dumps({"choices":[{"message":{"content":text}}]}).encode()
  self.send_response(200);self.send_header("Content-Type","application/json");self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
HTTPServer(("127.0.0.1",11434),Model).serve_forever()