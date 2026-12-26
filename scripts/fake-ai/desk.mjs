// What the window tests share: a workspace of its own, a stand-in model, and one run of the app.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";

export const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");

/** A model on this computer. `say(call)` gives the reply, as words or as { text, wait }. A reply
 * that still waits when the test is over never holds it up. */
export async function model(say) {
  const calls = [];
  const server = createServer((request, response) => {
    let body = "";
    request.on("data", (part) => (body += part)).on("end", () => {
      const { model: name, messages } = JSON.parse(body);
      const call = { model: name, system: messages[0].content, prompt: messages.at(-1).content, all: body };
      calls.push(call);
      const told = say(call, calls.length);
      const { text, wait = 0 } = typeof told === "string" ? { text: told } : told;
      setTimeout(() => response.writeHead(200, { "content-type": "application/json" })
        .end(JSON.stringify({ choices: [{ message: { content: text } }] })), wait).unref();
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { calls, url: `http://127.0.0.1:${server.address().port}`, close: () => { server.close(); server.closeAllConnections(); } };
}

/** The block at the end of a reply in which the model tells Vestra what to do. */
export const orders = (...list) => "\n```vestra\n" + list.map((one) => JSON.stringify(one)).join("\n") + "\n```";

export class Desk {
  constructor(home, lang = "id") {
    this.home = home;
    this.lang = lang;
    this.root = join(home, "com.vestra.productivity.dev", "workspace");
  }

  /** A new workspace after the first questions. */
  static async fresh(name, lang) {
    const temp = mkdtempSync(resolve(`native/target/${name}-`));
    console.log(temp);
    const desk = new Desk(join(temp, "seed"), lang);
    mkdirSync(desk.home);
    await desk.screen("welcome", ["welcome-name", { paste: "QA" }, "welcome-go"], { page: ["home"] });
    return desk;
  }

  /** The same workspace once more, so parts of a test can run side by side. */
  copy(name) {
    const home = join(this.home, "..", name);
    cpSync(this.home, home, { recursive: true });
    return new Desk(home, this.lang);
  }

  /** Reads or writes the workspace while the app is closed. */
  db(work) {
    const db = new DatabaseSync(join(this.root, ".vestra", "workspace.db"), { open: true });
    try { return work(db); } finally { db.close(); }
  }

  get(key) {
    return this.db((db) => db.prepare("SELECT value FROM settings WHERE key=?").get(key)?.value);
  }

  set(key, value) {
    this.db((db) => db.prepare("INSERT INTO settings(key,value,updated_at) VALUES(?,?,0) ON CONFLICT(key) DO UPDATE SET value=excluded.value")
      .run(key, value));
  }

  /** Makes the stand-in model the one that was chosen in Settings. */
  connect({ url }) {
    for (const [key, value] of [["kind", "ollama"], ["name", "QA"], ["url", url], ["model", "qa-one"]]) this.set(`provider.${key}`, value);
  }

  /** Runs the actions, saves a picture, and returns what the window shows by key, plus its text. */
  async screen(name, actions, { page = ["assistant"], size = "1280x800", lang = this.lang, env = {}, flags = [] } = {}) {
    console.log(name);
    const file = (ending) => join(this.home, name + ending);
    let t = 0;
    const events = actions.map((action) => {
      const { wait = 0.3, ...event } = typeof action === "string" ? { key: action } : action;
      t += wait;
      return { t, ...event };
    });
    writeFileSync(file(".json"), JSON.stringify(events));
    const own = { ...process.env, APPDATA: this.home, LOCALAPPDATA: this.home, VESTRA_WORKSPACE_ROOT: this.root, VESTRA_LANG: lang, ...env };
    // The app under test must not find the keys of the person who runs the test.
    for (const key of Object.keys(own)) if (/^(CLAUDE|ANTHROPIC|OPENAI|CODEX)/.test(key)) delete own[key];
    await promisify(execFile)(exe, ["--script", file(".json"), "--snap", file(".png"), "--tree", file(".tree.json"),
      "--scale", "1", ...flags, ...(size ? ["--size", size] : []), ...page], { env: own, windowsHide: true, timeout: 120000 });
    const keys = new Map();
    const words = [];
    (function walk(node) {
      if (node.key) keys.set(node.key, node);
      for (const text of [node.name, node.value]) if (typeof text === "string") words.push(text);
      for (const child of node.children ?? []) walk(child);
    })(JSON.parse(readFileSync(file(".tree.json"), "utf8")).accessibility);
    return { keys, text: words.join("\n") };
  }
}

/** Nothing happens for this many seconds, so work in the background can finish. */
export const rest = (wait) => ({ type: "move", x: 1, y: 1, wait });
/** Types a message, sends it, and waits for the answer. */
export const send = (words, wait = 2.5) => ["chat-input", { paste: words }, "ask", rest(wait)];
/** The middle of something on the screen, for a press by place. */
export const middle = ({ bounds: [x, y, w, h] }) => ({ x: x + w / 2, y: y + h / 2 });

/** Runs the named parts, all at once, and says which of them went wrong. */
export async function run(name, parts, wanted = process.argv.slice(3)) {
  const chosen = Object.entries(parts).filter(([part]) => !wanted.length || wanted.includes(part));
  const ended = await Promise.allSettled(chosen.map(([, work]) => work()));
  const wrong = ended.flatMap((one, at) => (one.status === "rejected" ? [[chosen[at][0], one.reason]] : []));
  for (const [part, reason] of wrong) console.error(`${part}:`, reason);
  if (wrong.length) throw new Error(`${name}: ${wrong.map(([part]) => part).join(", ")} failed`);
  console.log(`${name} passed`);
}
