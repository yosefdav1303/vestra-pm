// A page that wants a sign-in, such as a router: Vestra opens a browser window, the user signs in
// there, and the bot reads what the page shows. The user is played by this script, on a page it
// serves itself. Build with `--features dev-install` first.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Desk, model, orders, rest, run, send } from "./fake-ai/desk.mjs";

const PASSWORD = "kelapa-muda-31";
const started = Date.now();
const later = (ms) => new Promise((done) => setTimeout(done, ms));

/** A router whose status page is written by a script and only after a sign-in. */
async function router() {
  const seen = { password: "", pages: [] };
  const server = createServer((request, response) => {
    const inside = /session=ok/.test(request.headers.cookie ?? "");
    seen.pages.push(`${request.method} ${request.url} ${inside}`);
    if (request.method === "POST") {
      let body = "";
      request.on("data", (part) => (body += part)).on("end", () => {
        seen.password = new URLSearchParams(body).get("password");
        response.writeHead(303, { location: "/", "set-cookie": "session=ok; HttpOnly" }).end();
      });
      return;
    }
    response.writeHead(200, { "content-type": "text/html" }).end(inside
      ? `<title>Router QA</title><div id="out"></div><script>document.getElementById("out").innerText =
         "Connected devices: 17\\nWAN IP: 100.64.8.2\\nWi-Fi password: ${PASSWORD}-wifi"</script>`
      : `<title>Router QA</title><form method="post"><input name="user"><input type="password" name="password"><button>Sign in</button></form>`);
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { seen, server, port: server.address().port };
}

/** The user: finds the window that opened, types the password and presses the button. */
async function signIn(port) {
  for (const until = Date.now() + 60_000; Date.now() < until; await later(250)) {
    for (const name of readdirSync(tmpdir()).filter((name) => name.startsWith("vestra-page-"))) {
      const file = join(tmpdir(), name, "DevToolsActivePort");
      if (!existsSync(file) || statSync(file).mtimeMs < started) continue;
      const tools = readFileSync(file, "utf8").split("\n")[0].trim();
      const pages = await fetch(`http://127.0.0.1:${tools}/json/list`).then((reply) => reply.json(), () => []);
      const page = pages.find((page) => page.type === "page" && page.url.includes(`:${port}`));
      if (!page) continue;
      // Nobody types into a page that is still loading.
      await later(1500);
      const socket = new WebSocket(page.webSocketDebuggerUrl);
      await new Promise((done, failed) => Object.assign(socket, { onopen: done, onerror: failed }));
      socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: {
        expression: `document.querySelector("[type=password]").value = "${PASSWORD}"; document.querySelector("form").submit()` } }));
      await later(1500);
      socket.close();
      return join(tmpdir(), name);
    }
  }
  throw new Error("no window opened");
}

const seed = await Desk.fresh("bot-window");
await run("Sign-in window test", {
  async router() {
    const { seen, server, port } = await router();
    const ai = await model((call) => (call.prompt.includes("Connected devices: 17")
      ? "Ada 17 perangkat yang tersambung." : orders({ do: "read", page: `http://127.0.0.1:${port}/` })));
    const desk = seed.copy("router");
    desk.connect(ai);
    // First the permission for this address, then the window in which the user signs in.
    const asked = send(`cek router saya di http://127.0.0.1:${port} dong, berapa perangkat yang nyambung?`, 0.5);
    const window = await desk.screen("window", [...asked, { key: "bot-allow-yes", wait_s: 20 }, rest(6)], { flags: ["--realtime"] });
    assert.match(window.text, /Masuk ke 127\.0\.0\.1/);
    assert(window.keys.has("bot-allow-yes") && window.keys.has("bot-allow-no"));
    const user = signIn(port);
    const read = await desk.screen("signed-in", ["chat-history", "chat-new", ...asked, rest(20), { key: "bot-allow-yes", wait_s: 20 }, rest(5)], { flags: ["--realtime"] });
    await user;
    // Cancel closes the window and forgets what its pages stored, while Vestra goes on.
    const refused = await desk.screen("cancelled", ["chat-history", "chat-new", ...asked, { key: "bot-allow-no", wait_s: 20 }, rest(5)], { flags: ["--realtime"] });
    assert(!refused.keys.has("bot-allow-no"));
    ai.close();
    server.close();
    server.closeAllConnections();
    assert.equal(seen.password, PASSWORD);
    assert.match(read.text, /Ada 17 perangkat yang tersambung/);
    assert(!ai.calls.some((call) => call.all.includes(PASSWORD)), "neither password reaches the model");
    const left = readdirSync(tmpdir()).filter((name) => name.startsWith("vestra-page-") && statSync(join(tmpdir(), name)).birthtimeMs > started);
    assert.deepEqual(left, [], "nothing the pages stored is left");
  },
});
