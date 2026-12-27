"""A stand-in for Ollama that thinks for a while."""
import http.server, json, os, time
class H(http.server.BaseHTTPRequestHandler):
    def say(self, code, data):
        body = json.dumps(data).encode(); self.send_response(code)
        self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.say(200, {"models": [{"name": "fake"}], "data": [{"id": "fake"}]})
    def do_POST(self):
        asked = self.rfile.read(int(self.headers["content-length"])).decode()
        turns = json.loads(asked)["messages"]
        print(time.strftime("%H:%M:%S"), self.path, [len(turn["content"]) for turn in turns], flush=True)
        open("prompt.txt", "w", encoding="utf-8").write("\n=====\n".join(turn["content"] for turn in turns))
        time.sleep(11)
        if os.path.exists("fail.txt"): return self.say(500, {"error": {"message": "stand-in failed"}})
        self.say(200, {"choices": [{"message": {"content": "Kopi enak diminum pagi hari."}}], "usage": {"total_tokens": 9}})
        print(time.strftime("%H:%M:%S"), "answered", flush=True)
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 11434), H).serve_forever()
