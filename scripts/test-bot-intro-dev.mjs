// How a person finds Vestra Bot: the menu at the top left and the card that is shown once.
// Build with `--features dev-install` first.
import { DatabaseSync } from "node:sqlite";
import { execFile } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import assert from "node:assert/strict";

const exe = resolve(process.argv[2] || "native/target/debug/vestra-native.exe");
const temp = mkdtempSync(resolve("native/target/bot-intro-"));
const root = join(temp, "com.vestra.productivity.dev", "workspace");
console.log(temp);

/** Runs the actions, saves a picture, and returns what the window shows by key, plus its text. */
async function screen(name, actions, { page = "home", size = "1280x800", lang = "en" } = {}) {
  console.log(name);
  const file = (ending) => join(temp, name + ending);
  const events = actions.map((action, i) => ({
    t: (i + 1) / 4, ...(typeof action === "string" ? { key: action } : action),
  }));
  writeFileSync(file(".json"), JSON.stringify(events));
  const env = { ...process.env, APPDATA: temp, VESTRA_WORKSPACE_ROOT: root, VESTRA_LANG: lang };
  await promisify(execFile)(exe, ["--script", file(".json"), "--snap", file(".png"), "--tree",
    file(".tree.json"), "--scale", "1", "--size", size, page], { env, windowsHide: true, timeout: 90000 });
  const keys = new Map();
  const words = [];
  (function walk(node) {
    if (node.key) keys.set(node.key, node);
    for (const text of [node.name, node.value]) if (typeof text === "string") words.push(text);
    for (const child of node.children ?? []) walk(child);
  })(JSON.parse(readFileSync(file(".tree.json"), "utf8")).accessibility);
  return { keys, text: words.join("\n") };
}
const card = ["bot-intro", "bot-intro-open", "bot-intro-later"];
const shows = (seen, wanted, name) => {
  for (const key of card) assert.equal(seen.keys.has(key), wanted, `${name}: ${key}`);
};

const asked = await screen("welcome", []);
assert(asked.keys.has("welcome-go"));
shows(asked, false, "the first questions come before the card");
await screen("answered", ["welcome-name", { paste: "QA" }, "welcome-go"]);
const db = new DatabaseSync(join(root, ".vestra", "workspace.db"), { open: true });
const again = () => db.exec("DELETE FROM settings WHERE key='native.bot_intro'");

// The button names the side that is open, in every build, and says that it opens a menu.
const first = await screen("first", []);
const button = first.keys.get("app-switch");
assert.equal(button.value, "Vestra");
assert.doesNotMatch(first.text, /Vestra Dev/);
assert((await screen("menu", ["app-switch"])).keys.has("switch-bot"));

// The card stands right below that button and pushes the list down instead of covering it.
shows(first, true, "first");
assert.match(first.text, /Try Vestra Bot/);
const bottom = ([, y, , h]) => y + h;
assert(first.keys.get("bot-intro").bounds[1] >= bottom(button.bounds));
assert(first.keys.get("Search").bounds[1] >= bottom(first.keys.get("bot-intro").bounds) + 6);
const narrow = await screen("narrow", [], { size: "700x700" });
shows(narrow, true, "narrow");
const [x, y, w, h] = narrow.keys.get("bot-intro").bounds;
assert(x >= 52 && y >= 0 && x + w <= 700 && y + h <= 700, "narrow: the card is beside the small sidebar");
const indonesian = await screen("indonesian", [], { lang: "id" });
assert.match(indonesian.text, /Coba Vestra Bot/);
assert.doesNotMatch(indonesian.text, /Try Vestra Bot/);

// It is shown until Vestra Bot was opened once, whichever way, or until the person closes it.
shows(await screen("later", ["bot-intro-later"]), false, "later");
shows(await screen("later-restart", []), false, "later, after a restart");
for (const [name, way] of [["open", ["bot-intro-open"]], ["switch", ["app-switch", "switch-bot"]],
  ["home-card", ["home-assistant"]]]) {
  again();
  const bot = await screen(name, way);
  assert(bot.keys.has("chat-input"), `${name}: Vestra Bot is open`);
  assert.equal(bot.keys.get("app-switch").value, "Vestra Bot");
  shows(bot, false, name);
  shows(await screen(`${name}-restart`, []), false, `${name}, after a restart`);
}

db.close();
console.log("Vestra Bot introduction test passed");
