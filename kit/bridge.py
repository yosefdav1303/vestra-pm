"""Runs on the test Windows. Takes command files from the branch, hands them to one PowerShell,
stands between Vestra and the AI, and sends back what was printed, seen and asked."""
import http.server, json, os, pathlib, queue, re, subprocess, threading, time, urllib.request
ROOT = pathlib.Path.cwd(); OUT = ROOT.parent / "out"; IN = "diag/try-bot"; BACK = "diag/try-bot-out"
lock = threading.Lock(); asks = {}; dirty = threading.Event()
def git(*args, cwd=ROOT):
    done = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode: print("git", args[:3], done.stderr[-300:], flush=True)
    return done.stdout
def put(name, words, mode="w"):
    with lock:
        with open(OUT / name, mode, encoding="utf-8", newline="\n") as f: f.write(words)
    dirty.set()
class AI(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def say(self, code, data):
        body = json.dumps(data).encode()
        try:
            self.send_response(code); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(body))); self.end_headers(); self.wfile.write(body)
        except OSError as e: put("ai.log", f"{time.strftime('%H:%M:%S')} the app hung up: {e}\n", "a")
    def do_GET(self): self.say(200, {"models": [{"name": "claude-tester"}], "data": [{"id": "claude-tester"}]})
    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        model = asked.get("model", ""); start = time.time()
        with lock: n = len(asks) + 1; asks[n] = None
        put(f"ask-{n:03}.json", json.dumps(asked, ensure_ascii=False, indent=1))
        put("ai.log", f"{time.strftime('%H:%M:%S')} ask {n} model {model} sizes {[len(str(t['content'])) for t in asked['messages']]}\n", "a")
        if model.startswith("claude"):
            while asks[n] is None and time.time() - start < 125: time.sleep(0.3)
            said = asks[n]
            if said is None: said = ""
            if said.startswith("HTTP "): code, _, why = said[5:].partition(" "); reply = (int(code), {"error": {"message": why.strip()}})
            else: reply = (200, {"choices": [{"message": {"role": "assistant", "content": said}}], "usage": {"total_tokens": sum(len(str(t["content"])) for t in asked["messages"]) // 4 + len(said) // 4}})
        else:
            asked["reasoning_effort"] = "none"
            try:
                call = urllib.request.Request("http://127.0.0.1:11435/v1/chat/completions", json.dumps(asked).encode(), {"content-type": "application/json"})
                with urllib.request.urlopen(call, timeout=600) as r: data = json.load(r)
                reply = (200, data); put(f"said-{n:03}.md", data["choices"][0]["message"]["content"])
            except Exception as e: reply = (500, {"error": {"message": f"local model: {e}"}})
        put("ai.log", f"{time.strftime('%H:%M:%S')} answered {n} after {time.time() - start:.0f} s\n", "a")
        self.say(*reply)
    def log_message(self, *a): pass
def shell():
    """One command after the other in a PowerShell that keeps its state."""
    p = subprocess.Popen(["pwsh", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", "-"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", cwd=ROOT)
    done = queue.Queue(); now = {"n": None}
    def read():
        for line in p.stdout:
            if line.startswith("@@DONE"): done.put(1); continue
            if now["n"]: put(f"{now['n']}.txt", line, "a")
        done.put(1)
    threading.Thread(target=read, daemon=True).start()
    def run(n, path):
        now["n"] = n; put(f"{n}.txt", "", "a")
        p.stdin.write(f"try {{ . '{path}' *>&1 | Out-String -Stream -Width 700 }} catch {{ \"ERROR $_ $($_.ScriptStackTrace)\" }}; '@@DONE'\n"); p.stdin.flush(); done.get()
        put(f"{n}.done", "done\n")
    p.stdin.write("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $env:PYTHONIOENCODING='utf-8'; $out='" + str(OUT) + "'\n"); p.stdin.flush()
    return run
def send():
    while True:
        dirty.wait(); time.sleep(0.4); dirty.clear()
        with lock: git("add", "-A", cwd=OUT)
        git("commit", "-qm", "What the test Windows shows", cwd=OUT); git("push", "-q", "origin", f"HEAD:{BACK}", cwd=OUT)
if __name__ == "__main__":
    git("config", "--global", "user.name", "vestra-test"); git("config", "--global", "user.email", "vestra-test@users.noreply.github.com"); git("config", "--global", "core.autocrlf", "false")
    OUT.mkdir(exist_ok=True); git("init", "-q", cwd=OUT)
    git("remote", "add", "origin", git("remote", "get-url", "origin").strip(), cwd=OUT)
    # The checkout keeps its access in the settings of its own folder.
    for line in subprocess.run(["git", "config", "--includes", "--get-regexp", "http.*extraheader"], cwd=ROOT, capture_output=True, text=True).stdout.splitlines():
        key, _, value = line.partition(" "); git("config", key, value, cwd=OUT)
    run_id = (ROOT / "start.txt").read_text().strip(); put("run.txt", run_id + "\n")
    git("add", "-A", cwd=OUT); git("commit", "-qm", "Start", cwd=OUT); git("push", "-qf", "origin", f"HEAD:{BACK}", cwd=OUT)
    threading.Thread(target=send, daemon=True).start()
    threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 11434), AI).serve_forever, daemon=True).start()
    work = queue.Queue(); run = shell(); seen = set()
    def work_on():
        while True: run(*work.get())
    threading.Thread(target=work_on, daemon=True).start()
    git("fetch", "-q", "origin", IN)
    seen.update(git("ls-tree", "-r", "--name-only", "FETCH_HEAD", "cmd").split())  # what an earlier run did
    put("ready.txt", "ready\n")
    while True:
        git("fetch", "-q", "--depth=1", "origin", IN)
        for path in sorted(git("ls-tree", "-r", "--name-only", "FETCH_HEAD", "cmd").split()):
            if path in seen: continue
            seen.add(path); words = git("show", f"FETCH_HEAD:{path}"); name = pathlib.PurePosixPath(path).name
            if name == "stop": time.sleep(3); raise SystemExit(0)
            if name.startswith("say-"): asks[int(re.findall(r"\d+", name)[0])] = words.rstrip("\n"); continue
            here = ROOT / "ran"; here.mkdir(exist_ok=True); (here / name).write_text(words, encoding="utf-8-sig"); work.put((name[:-4], here / name))
        time.sleep(1.2)
