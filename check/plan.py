"""A stand-in for Ollama that sets three routines, answers one question slowly, and writes the reports."""
import datetime, http.server, json, sys, time
def orders():
    now = datetime.datetime.now(); lines = []
    for title, wait in [("Ringkasan stok", 3), ("Ringkasan kasir", 6), ("Ringkasan kirim", 10)]:
        at = now + datetime.timedelta(minutes=wait)
        lines.append(json.dumps({"do": "routine", "title": title, "topics": [title + " toko"], "date": at.strftime("%Y-%m-%d"), "time": at.strftime("%H:%M"), "workspace": True}))
    return "Siap, tiga ringkasan sudah kujadwalkan.\n```vestra\n" + "\n".join(lines) + "\n```"
REPORT = "## Laporan toko\n\nSemua cabang sudah lapor.\n\n" + "\n".join(f"- **Barang {n}:** stok aman, tidak ada yang perlu dipesan hari ini." for n in range(1, 26))
class H(http.server.BaseHTTPRequestHandler):
    def say(self, code, data):
        body = json.dumps(data).encode(); self.send_response(code)
        self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.say(200, {"models": [{"name": "fake"}], "data": [{"id": "fake"}]})
    def do_POST(self):
        turns = json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
        last = turns[-1]["content"].strip()
        kind = "schedule" if last.endswith("atur tiga hal itu untukku") else "slow" if last.endswith("pelan pelan") else "report"
        time.sleep(40 if kind == "slow" else 2)
        said = {"schedule": orders, "slow": lambda: "Toko pertamamu buka tahun 1998, dan pelanggan pertamanya masih datang sampai sekarang.", "report": lambda: REPORT}[kind]()
        print(time.strftime("%H:%M:%S"), kind, repr(last[-90:]), flush=True)
        self.say(200, {"choices": [{"message": {"content": said}}], "usage": {"total_tokens": 9}})
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 11434), H).serve_forever()
