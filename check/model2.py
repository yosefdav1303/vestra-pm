"""A stand-in model: the first time it sees a numbered question it may ask for a web search, then it answers."""
import http.server, json, os, re, time
seen = set()
def note(*words):
    with open("asked.txt", "a", encoding="utf-8") as out: out.write(time.strftime("%H:%M:%S ") + " ".join(map(str, words)) + "\n")
class H(http.server.BaseHTTPRequestHandler):
    def say(self, data):
        body = json.dumps(data).encode(); self.send_response(200)
        self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.say({"models": [{"name": "fake"}], "data": [{"id": "fake"}]})
    def do_POST(self):
        turns = json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
        user = turns[-1]["content"]; ids = re.findall(r"nomor (\d+)", user); n = ids[-1] if ids else "?"
        time.sleep(float(os.environ.get("MODEL_DELAY", "0.4")))
        links = len(re.findall(r"https?://", user))
        if "cari di web" in user and n not in seen and links < 3:
            seen.add(n); note("order", n, [len(t["content"]) for t in turns], "links", links)
            return self.say({"choices": [{"message": {"content": '```vestra\n{"do":"search","words":["harga semen %s","harga semen terbaru toko bangunan %s"]}\n```' % (n, n)}}], "usage": {"total_tokens": 9}})
        seen.add(n)
        self.say({"choices": [{"message": {"content": ("Jawaban nomor %s. " % n) + "Harga semen berbeda di tiap toko dan kota. " * 12}}], "usage": {"total_tokens": 9}})
        note("final", n, [len(t["content"]) for t in turns], "links", links)
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 11434), H).serve_forever()
