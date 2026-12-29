"""A stand-in for Ollama that sets three routines, answers one question slowly, and writes the reports."""
import datetime, http.server, json, sys, time
def orders():
    now = datetime.datetime.now(); lines = []
    for title, wait in [("Ringkasan stok", 2)]:
        at = now + datetime.timedelta(minutes=wait)
        lines.append(json.dumps({"do": "routine", "title": title, "topics": [title + " toko"], "date": at.strftime("%Y-%m-%d"), "time": at.strftime("%H:%M"), "workspace": True}))
    return "Siap, satu ringkasan sudah kujadwalkan.\n```vestra\n" + "\n".join(lines) + "\n```"
def retry_order():
    at=datetime.datetime.now()+datetime.timedelta(days=1)
    order={"do":"routine","title":"UAT Retry","topics":["Synthetic retry report"],"date":at.strftime("%Y-%m-%d"),"time":at.strftime("%H:%M"),"workspace":True}
    return "Siap, periksa rutinitas sebelum dimulai.\n```vestra\n"+json.dumps(order)+"\n```"
REPORT = "## Laporan toko\n\nSemua cabang sudah lapor.\n\n" + "\n".join(f"- **Barang {n}:** stok aman, tidak ada yang perlu dipesan hari ini." for n in range(1, 26))
class H(http.server.BaseHTTPRequestHandler):
    def say(self, code, data):
        body = json.dumps(data).encode(); self.send_response(code)
        self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.say(200, {"models": [{"name": "fake"}], "data": [{"id": "fake"}]})
    def do_POST(self):
        turns = json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
        last = turns[-1]["content"].strip()
        suffixes={"uat queue first pelan pelan":"queue_first","uat queue second":"queue_second","uat queue third":"queue_third","uat queue approval pelan pelan":"queue_approval","buat uat retry itu untukku":"retry_schedule"}
        kind=next((value for suffix,value in suffixes.items() if last.endswith(suffix)),None)
        if kind is None:
            kind="schedule" if last.endswith("atur tiga hal itu untukku") else "slow" if last.endswith("pelan pelan") else "report"
        time.sleep({"queue_first":65,"queue_approval":40,"slow":40,"report":45}.get(kind,2))
        said={"schedule":orders,"retry_schedule":retry_order,"slow":lambda:"Toko pertamamu buka tahun 1998, dan pelanggan pertamanya masih datang sampai sekarang.","report":lambda:REPORT,"queue_first":lambda:"UAT_QUEUE_FIRST_OK","queue_second":lambda:"UAT_QUEUE_SECOND_OK","queue_third":lambda:"UAT_QUEUE_THIRD_OK","queue_approval":lambda:"UAT_APPROVAL Apakah kamu setuju?"}[kind]()
        print(time.strftime("%H:%M:%S"), kind, repr(last[-90:]), flush=True)
        self.say(200, {"choices": [{"message": {"content": said}}], "usage": {"total_tokens": 9}})
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 11434), H).serve_forever()
