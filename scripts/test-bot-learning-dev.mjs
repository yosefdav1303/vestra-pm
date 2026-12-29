// What a bot keeps to itself: the files of one chat, a way of working it was taught in an earlier
// version, and its face. A request in flight can be watched and stopped. The stand-in model
// records what leaves the app, so a lucky answer proves nothing.
// Build with `--features dev-install` first.
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { Desk, model, rest, run, send } from "./fake-ai/desk.mjs";

const seed = await Desk.fresh("bot-learning");
const csv = (name, rows) => {
  const path = join(seed.home, "..", name);
  writeFileSync(path, "id,reference,date,amount\n" + rows.join("\n"));
  return path;
};
const setA = [
  csv("bank-a.csv", ["A1,R11,2026-12-01,100", "A2,,2026-12-02,200"]),
  csv("book-a.csv", ["X1,R11,2026-12-01,100", "X2,R12,2026-12-02,200"]),
];
const setB = [
  csv("bank-b.csv", ["B1,R31,2026-12-11,310", "B4,R99,2026-12-14,720"]),
  csv("book-b.csv", ["Y1,R31,2026-12-11,310", "Y5,R35,2026-12-14,720"]),
];
const ASK = "Rekonsiliasi kedua berkas ini";
const RULE = "Cocokkan nomor referensi lebih dulu";
const attach = (words, wait) => ["bot-tools", "chat-attach", ...send(words, wait)];
const picked = (files, more = {}) => ({ ...more, env: { VESTRA_PICK_PATHS: files.join("|") } });

/** A workspace with two more bots, and a model that answers after `wait` milliseconds. */
async function office(name) {
  const wait = { ms: 0 };
  const ai = await model(() => ({ text: "Selesai diperiksa.", wait: wait.ms }));
  const desk = seed.copy(name);
  desk.connect(ai);
  for (const bot of ["Treasury QA", "Manager QA"]) {
    await desk.screen("add-" + bot[0], ["bot-add", "bot-name", { paste: bot }, "bot-create", rest(0.5)]);
  }
  return { desk, ai, wait };
}

await run("Learning test", {
  /** One line while it works, the rest behind a press, and Stop. */
  async working() {
    const { desk, ai, wait } = await office("working");
    wait.ms = 20000;
    const running = await desk.screen("running", ["bot-1", ...attach(ASK, 1.5)], picked(setA));
    for (const key of ["bot-working", "bot-process", "bot-stop"]) assert(running.keys.has(key), key);
    assert(!running.keys.has("bot-process-steps"), "what it read stays folded");
    const open = await desk.screen("opened", ["bot-1", "chat-history", "chat-new", ...attach(ASK, 1.5), "bot-process", rest(0.3)], picked(setA));
    assert(open.keys.has("bot-process-steps"));
    assert.match(open.text, /bank-a\.csv/);
    const stopped = await desk.screen("stopped", ["bot-1", "chat-history", "chat-new", ...attach(ASK, 1.5), "bot-stop", rest(0.5)], picked(setA));
    assert(!stopped.keys.has("bot-working") && !stopped.keys.has("bot-stop"));
    assert(stopped.keys.has("chat-input"));
    ai.close();
  },
  /** The files of one chat stay in it, also for the same bot. */
  async files() {
    const { desk, ai } = await office("files");
    await desk.screen("set-a", ["bot-1", ...attach(ASK)], picked(setA));
    assert(ai.calls.at(-1).all.includes("A1,R11"));
    await desk.screen("set-b", ["bot-1", "chat-history", "chat-new", ...attach(ASK)], picked(setB));
    assert(ai.calls.at(-1).all.includes("B4,R99"));
    assert.doesNotMatch(ai.calls.at(-1).all, /A1,R11/);
    ai.close();
  },
  /** A skill from an earlier version still works for its own bot, and can be taken away. */
  async skill() {
    const { desk, ai } = await office("skill");
    desk.db((db) => {
      db.exec("INSERT INTO bot_skills(id,bot,project,active,next) VALUES(1,1,NULL,1,2)");
      db.prepare("INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(1,1,?,?,1,NULL,0)").run(
        JSON.stringify({ name: "Rekonsiliasi transaksi", purpose: "Cara mencocokkan bank dan buku",
          triggers: ["rekonsiliasi dua berkas"], steps: [RULE], limits: [], stops: ["Ada lebih dari satu kandidat"] }),
        JSON.stringify({ chat: 1, turn: 1, manual: false }));
    });
    await desk.screen("used", ["bot-1", ...attach(ASK)], picked(setA));
    assert(ai.calls.at(-1).system.includes(RULE));
    await desk.screen("other-bot", ["bot-2", ...attach(ASK)], picked(setA));
    assert(!ai.calls.at(-1).all.includes(RULE));
    const known = await desk.screen("settings", ["bot-1", rest(0.3), "bot-profile", rest(0.5)]);
    assert(known.keys.has("bot-skill-1") && known.keys.has("bot-skill-remove-1"));
    assert.match(known.text, /Rekonsiliasi transaksi/);
    await desk.screen("removed", ["bot-1", rest(0.3), "bot-profile", rest(0.5), "bot-skill-remove-1", rest(0.4)]);
    await desk.screen("without", ["bot-1", "chat-history", "chat-new", ...attach(ASK)], picked(setA));
    assert(!ai.calls.at(-1).all.includes(RULE));
    ai.close();
  },
  /** Its face, the conversations, the model list and a narrow window. */
  async look() {
    const { desk, ai } = await office("look");
    await desk.screen("face", ["bot-1", rest(0.3), "bot-profile", rest(0.5), "bot-animal-deer", "bot-create", rest(0.4)]);
    assert.equal(desk.db((db) => db.prepare("SELECT animal FROM bots WHERE id=1").get().animal), "deer");
    const history = await desk.screen("history", ["bot-1", "chat-history", "chat-find", { paste: "tidak-ada" }, rest(0.3)]);
    assert.match(history.text, /Tidak ada percakapan yang cocok/);
    await desk.screen("models", ["bot-1", "chat-model-trigger", rest(0.4)]);
    const narrow = await desk.screen("narrow", ["bot-profile", rest(0.5)], { size: "560x700" });
    assert(narrow.keys.has("bot-instructions") && narrow.keys.has("bot-create"));
    ai.close();
  },
});
