import http.server, json, time
forecast="""# Synthetic finance forecast
## H1 observed results USD
H1 revenue $750,000; EBITDA $180,000; gross margin 40%.
Source: synthetic scenario.
## Q3 revenue forecast USD
| Period | Actual | Forecast |
| --- | --- | --- |
| Jul | | 160000 |
| Aug | | 170000 |
| Sep | | 180000 |
Source: synthetic scenario, explicit test values
Assumptions: linear $10k/month increase, no actual Q3 observations
## Q3 conditional result USD
Forecast revenue $510,000 and EBITDA $144,000; conditional, not actual.
Source: synthetic test fixture
Assumptions: supplied scenario only"""
class H(http.server.BaseHTTPRequestHandler):
 def say(self, data):
  body=json.dumps(data).encode()
  self.send_response(200);self.send_header("content-type","application/json");self.send_header("content-length",str(len(body)));self.end_headers();self.wfile.write(body)
 def do_GET(self): self.say({"models":[{"name":"fake"}],"data":[{"id":"fake"}]})
 def do_POST(self):
  turns=json.loads(self.rfile.read(int(self.headers["content-length"])))["messages"]
  system=turns[0]["content"]; last=turns[-1]["content"].strip()
  if last.endswith("buat PPT hasil forecasting"):
   assert "editable PowerPoint deck" in system
   text=forecast;kind="forecast"
  elif last.endswith("buat PPT forecasting tanpa data"):
   assert "editable PowerPoint deck" in system
   text="# Missing forecast data\n## Unknown\nNo chart data supplied.";kind="invalid_chart"
  elif last.endswith("buatkan proposal presentasi"):
   assert "editable PowerPoint deck" in system
   text="# Synthetic proposal\n## Scope\nDraft scope with placeholder budget.";kind="proposal"
  elif last.endswith("buat dokumen Word"):
   assert "editable PowerPoint deck" not in system
   text="# Synthetic Word report\n## Scope\nDraft narrative.";kind="word"
  else:
   text="Synthetic summary";kind="other"
  print(kind,flush=True)
  self.say({"choices":[{"message":{"content":text}}],"usage":{"total_tokens":9}})
 def log_message(self,*a): pass
http.server.ThreadingHTTPServer(("127.0.0.1",11434),H).serve_forever()
