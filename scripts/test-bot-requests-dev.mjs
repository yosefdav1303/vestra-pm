// What people ask Vestra Bot for, tried in the real window with a stand-in model: a whole order
// in one sentence, a filled board, a plain answer, their own files and pages, what it remembers,
// and taking a bot away. Build with `--features dev-install` first.
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
import { Desk, middle, model, orders, rest, run, send } from "./fake-ai/desk.mjs";

const seed = await Desk.fresh("bot-requests");

/** A copy of the workspace whose bots ask `say`. */
async function bot(name, say) {
  const ai = await model(say);
  const desk = seed.copy(name);
  desk.connect(ai);
  return { desk, ai };
}
const none = (seen, pattern, why) => {
  const found = [...seen.keys.keys()].filter((key) => pattern.test(key));
  assert.deepEqual(found, [], why);
};

const parts = {
  /** One sentence with a day, a time and three topics becomes one routine that holds them all. */
  async routine() {
    const topics = ["Yang perlu disiapkan hari itu", "Kurs yen", "Harga emas"];
    const { desk, ai } = await bot("routine", () => "Siap, tiap Kamis jam 10.00 gue siapin ketiganya." + orders({
      do: "routine", title: "Persiapan Kamis", topics, days: ["thu"], time: "10:00",
      search: ["kurs yen rupiah hari ini", "harga emas hari ini"], workspace: true }));
    const seen = await desk.screen("ordered", send("ingetin tiap kamis jam 10: yang harus disiapin hari itu, kurs yen, harga emas"));
    assert.equal(ai.calls.length, 1, "one request, no question back");
    assert(seen.keys.has("bot-did-1"));
    assert.match(seen.text, /Persiapan Kamis/);
    assert.match(seen.text, /Kamis/);
    const jobs = desk.db((db) => db.prepare("SELECT config,enabled FROM bot_jobs").all());
    assert.equal(jobs.length, 1);
    assert.equal(jobs[0].enabled, 1);
    for (const topic of topics) assert(jobs[0].config.includes(topic), topic);
    const work = await desk.screen("my-work", ["bot-work", rest(0.6)]);
    assert.match(work.text, /Persiapan Kamis/);
    assert.match(work.text, /10[:.]00/);
    // Undo takes it away again.
    const undone = await desk.screen("undone", ["chat-history", rest(0.4), `chat-open-${chatOf(desk)}`, rest(0.4), "bot-did-undo-1", rest(0.6)]);
    assert.doesNotMatch(undone.text, /Tidak tersimpan/);
    assert.equal(desk.db((db) => db.prepare("SELECT COUNT(*) AS n FROM bot_jobs").get().n), 0);
    ai.close();
  },
  /** Trying a routine shows that it is running, and then leads to its report. */
  async tryout() {
    const say = (wait) => (call) => (/one scheduled routine/.test(call.system)
      ? { text: "# Kurs pagi\n\nYen 118 rupiah.", wait }
      : "Siap, tiap hari jam 07.00." + orders({ do: "routine", title: "Kurs pagi", topics: ["Kurs yen"], days: ["daily"], time: "07:00", workspace: false }));
    // The first report never comes, so a slow computer still sees the routine at work.
    const { desk, ai } = await bot("tryout", say(600_000));
    const { desk: other, ai: quick } = await bot("tryout-ready", say(0));
    const tried = [...send("tiap hari jam 7 siapin kurs yen"), "routine-run-1"];
    const seen = { type: "move", key: "routine-result-1", wait_s: 30 };
    const [busy, ready] = await Promise.all([
      desk.screen("busy", [...tried, rest(0.8)]),
      other.screen("ready", [...tried, seen, rest(0.4)]),
    ]);
    assert(busy.keys.has("routine-busy-1") && !busy.keys.has("routine-run-1"), "it shows that it is running");
    assert(ready.keys.has("routine-run-1") && !ready.keys.has("routine-busy-1"));
    assert.match(ready.text, /Laporan baru: 1/);
    const report = await other.screen("opened", ["chat-history", rest(0.4), `chat-open-${chatOf(other)}`, rest(0.4), "routine-result-1", rest(0.6)]);
    assert.match(report.text, /Yen 118 rupiah/);
    assert.doesNotMatch(report.text, /Laporan baru/, "opening it is enough");
    ai.close();
    quick.close();
  },
  /** A project with its board, made only because the user said so. */
  async board() {
    const { desk, ai } = await bot("board", () => "Board Renovasi sudah gue isi." + orders(
      { do: "project", title: "Renovasi", about: "Dapur dan teras" },
      { do: "task", title: "Ukur dapur", project: "Renovasi", status: "done" },
      { do: "task", title: "Pilih keramik", project: "Renovasi", status: "in_progress", priority: "high" },
      { do: "task", title: "Pesan tukang", project: "Renovasi", status: "todo", due: `${new Date().getFullYear() + 1}-02-03 09:00` },
      { do: "note", title: "Anggaran renovasi", body: "- Keramik\n- Tukang", project: "Renovasi" }));
    const seen = await desk.screen("filled", send("buatin project renovasi, isi boardnya, dan catat anggarannya"));
    assert(seen.keys.has("bot-did-1") && seen.keys.has("bot-did-undo-1"));
    const tasks = () => desk.db((db) => db.prepare(
      "SELECT t.title,t.status FROM tasks t JOIN projects p ON p.id=t.project_id WHERE p.name='Renovasi' AND t.deleted_at IS NULL ORDER BY t.title").all());
    assert.deepEqual(tasks().map((task) => [task.title, task.status]), [["Pesan tukang", "todo"], ["Pilih keramik", "in_progress"], ["Ukur dapur", "done"]]);
    const board = await desk.screen("board", [rest(1)], { page: ["scrum"] });
    for (const title of ["Pilih keramik", "Pesan tukang"]) assert(board.text.includes(title), title);
    assert.equal(desk.db((db) => db.prepare("SELECT body FROM notes WHERE title='Anggaran renovasi'").get().body), "- Keramik\n- Tukang");
    await desk.screen("undone", ["chat-history", rest(0.4), `chat-open-${chatOf(desk)}`, rest(0.4), "bot-did-undo-1", rest(0.8)]);
    assert.deepEqual(tasks(), []);
    ai.close();
  },
  /** A question gets an answer and nothing else: no buttons to save, no sources, no task. */
  async plain() {
    const { desk, ai } = await bot("plain", (call) => (/12 x 12/.test(call.prompt) ? "144." : "Halo! Ada yang bisa gue bantu?"));
    const first = await desk.screen("empty", [rest(0.6)]);
    none(first, /^bot-example|^bot-option|^bot-suggest/, "nothing is offered before a question");
    const seen = await desk.screen("answers", [...send("halo"), ...send("12 x 12 berapa?")]);
    assert.match(seen.text, /Halo! Ada yang bisa gue bantu\?/);
    assert.match(seen.text, /144\./);
    none(seen, /^bot-did|^bot-save|^bot-follow|^bot-example|^skill|^chat-page|^bot-source/, "only the answer");
    assert.equal(desk.db((db) => db.prepare("SELECT COUNT(*) AS n FROM tasks").get().n), 0);
    ai.close();
  },
  /** A folder is read after one permission, and what is secret in it stays here. */
  async folder() {
    // Vestra Bot never looks into program folders and folders that start with a dot, and this
    // checkout may lie in one.
    const folder = mkdtempSync(join(process.env.PUBLIC ?? homedir(), "Arsip QA "));
    parts.folder.clean = () => rmSync(folder, { recursive: true, force: true });
    writeFileSync(join(folder, "notulen rapat.txt"), "Rapat vendor pindah ke Kamis.\npassword wifi: jeruk-bali-77\n");
    writeFileSync(join(folder, "anggaran.csv"), "pos,jumlah\nsewa,1200\n");
    const { desk, ai } = await bot("folder", (call) => {
      if (call.prompt.includes("Rapat vendor pindah")) return "Rapat vendor pindah ke Kamis.";
      if (call.prompt.includes("notulen rapat.txt")) return orders({ do: "read", file: join(folder, "notulen rapat.txt") });
      return orders({ do: "read", folder });
    });
    const asks = await desk.screen("asks", send(`cek isi folder ${folder} dong, ada kabar apa?`));
    assert(asks.keys.has("bot-allow-1") && asks.keys.has("bot-allow-yes") && asks.keys.has("bot-allow-no"));
    assert(!ai.calls.some((call) => call.all.includes("notulen")), "nothing is read before the user allows it");
    const seen = await desk.screen("allowed", [...send(`cek isi folder ${folder} dong, ada kabar apa?`), "bot-allow-yes", rest(6)]);
    assert.match(seen.text, /Rapat vendor pindah ke Kamis\./);
    assert(!ai.calls.some((call) => call.all.includes("jeruk-bali-77")), "a password never leaves this computer");
    // Settings lists the folder and takes the permission back.
    const settings = await desk.screen("settings", ["bot-profile", rest(0.6)]);
    assert(settings.keys.has("bot-reach-0"));
    const taken = await desk.screen("taken-back", ["bot-profile", rest(0.6), "bot-reach-remove-0", rest(0.4)]);
    assert(!taken.keys.has("bot-reach-0"));
    ai.close();
  },
  /** A page on the user's own network, such as a router. */
  async page() {
    const router = createServer((request, response) => response.writeHead(200, { "content-type": "text/html" }).end(
      `<html><head><title>Router QA</title></head><body><h1>Status</h1><table><tr><td>WAN IP</td><td>100.64.3.9</td></tr>
       <tr><td>Connected devices</td><td>14</td></tr><tr><td>Uptime</td><td>21 days</td></tr></table>
       <p>The connection is up and every service is running normally today.</p></body></html>`));
    await new Promise((done) => router.listen(0, "127.0.0.1", done));
    const site = `127.0.0.1:${router.address().port}`;
    const { desk, ai } = await bot("page", (call) => (call.prompt.includes("Connected devices")
      ? "Router lo nyala, 14 perangkat tersambung." : orders({ do: "read", page: site })));
    const seen = await desk.screen("router", [...send(`cek router saya di ${site}`), "bot-allow-yes", rest(5)]);
    assert.match(seen.text, /14 perangkat tersambung/);
    ai.close();
    router.close();
  },
  /** What it learned stays after a restart, goes along with later questions, and can be forgotten. */
  async memory() {
    const { desk, ai } = await bot("memory", (call) => (/vegetarian/.test(call.prompt) && !/makan apa/.test(call.prompt)
      ? "Oke, gue inget." + orders({ do: "remember", fact: "Tidak makan daging" }) : "Coba gado-gado."));
    const kept = await desk.screen("told", send("gue vegetarian ya"));
    assert(JSON.parse(desk.get("assistant.project_memory")).length === 1);
    assert.match(kept.text, /Tidak makan daging/);
    await desk.screen("later", ["chat-history", "chat-new", ...send("enaknya makan apa malam ini?")]);
    assert(ai.calls.at(-1).all.includes("Tidak makan daging"), "a new chat after a restart still knows it");
    // Another bot is told nothing of it.
    await desk.screen("other", ["bot-add", "bot-name", { paste: "Riset QA" }, "bot-create", rest(0.6), ...send("enaknya makan apa malam ini?")]);
    assert(!ai.calls.at(-1).all.includes("Tidak makan daging"));
    const settings = await desk.screen("settings", ["bot-0", rest(0.4), "bot-profile", rest(0.6)]);
    const fact = [...settings.keys.keys()].find((key) => /^bot-fact-remove-/.test(key));
    assert(fact, "settings show what it remembers");
    await desk.screen("forgotten", ["bot-0", rest(0.4), "bot-profile", rest(0.6), fact, rest(0.6)]);
    assert.equal(JSON.parse(desk.get("assistant.project_memory")).length, 0);
    ai.close();
  },
  /** A long chat is summarised behind the scenes, and nothing in it is lost on the screen. */
  async long() {
    const { desk, ai } = await bot("long", (call) => (/keep the memory of a chat/.test(call.system)
      ? "Pengguna menyiapkan pameran di Bandung tanggal 9 Maret." : "Siap."));
    await desk.screen("first", send("kita bahas pameran ya"));
    const chats = JSON.parse(desk.get("native.chats"));
    const words = (at) => `Bagian ${at}: ` + "stan, tiket, brosur dan jadwal jaga dibahas lagi. ".repeat(50);
    chats.chats[0].turns = Array.from({ length: 20 }, (_, at) => [at % 2 === 0, words(at)]);
    desk.set("native.chats", JSON.stringify(chats));
    const open = ["chat-history", rest(0.4), `chat-open-${chats.chats[0].id}`, rest(0.4)];
    const before = ai.calls.length;
    const seen = await desk.screen("grown", [...open, ...send("lanjut ya", 5)]);
    const made = ai.calls.slice(before);
    assert.equal(made.length, 2, "the answer, and the summary behind it");
    assert.match(made[1].system, /keep the memory of a chat/);
    none(seen, /fold|summary/, "the user sees no sign of it");
    const saved = JSON.parse(desk.get("native.chats")).chats[0];
    assert.match(saved.summary, /pameran di Bandung/);
    assert.equal(saved.turns.length, 22, "every message is still there");
    await desk.screen("after", [...open, ...send("tanggal berapa pamerannya?")]);
    const last = ai.calls.at(-1).all;
    assert(last.includes("pameran di Bandung tanggal 9 Maret") && !last.includes("Bagian 1:"));
    ai.close();
  },
  /** A right click on a bot, one question, and it is gone. Vestra itself cannot be deleted. */
  async remove() {
    const { desk, ai } = await bot("remove", () => "Oke.");
    const made = await desk.screen("added", ["bot-add", "bot-name", { paste: "Bot sementara" }, "bot-create", rest(0.6)]);
    const click = (key) => ({ type: "secondary-click", ...middle(made.keys.get(key)) });
    assert(!(await desk.screen("own", [rest(0.6), click("bot-0"), rest(0.4)])).keys.has("bot-row-delete"));
    const menu = await desk.screen("menu", [rest(0.6), click("bot-1"), rest(0.4)]);
    assert(menu.keys.has("bot-row-menu") && menu.keys.has("bot-row-delete"));
    const asks = await desk.screen("asks", [rest(0.6), click("bot-1"), rest(0.4), "bot-row-delete", rest(0.4)]);
    assert.match(asks.text, /Hapus Bot sementara\?/);
    const kept = await desk.screen("kept", [rest(0.6), click("bot-1"), rest(0.4), "bot-row-delete", rest(0.4), "bot-delete-cancel", rest(0.4)]);
    assert(kept.keys.has("bot-1"));
    const gone = await desk.screen("gone", [rest(0.6), click("bot-1"), rest(0.4), "bot-row-delete", rest(0.4), "bot-delete-confirm", rest(0.6)]);
    assert(!gone.keys.has("bot-1") && gone.keys.has("bot-0"));
    assert(!(await desk.screen("gone-restart", [rest(0.6)])).keys.has("bot-1"));
    ai.close();
  },
  /** Settings of a bot: a name, its job in plain words, a face, what it knows and may read. */
  async settings() {
    const { desk, ai } = await bot("settings", () => "Oke.");
    await desk.screen("made", ["bot-add", "bot-name", { paste: "Kas QA" }, "bot-instructions", { paste: "Pantau kas harian" }, "bot-create", rest(0.6)]);
    assert.deepEqual({ ...desk.db((db) => db.prepare("SELECT name,instructions FROM bots WHERE id=1").get()) }, { name: "Kas QA", instructions: "Pantau kas harian" });
    const seen = await desk.screen("open", ["bot-1", rest(0.4), "bot-profile", rest(0.6)]);
    for (const key of ["bot-name", "bot-instructions", "bot-animal-cat", "bot-fact-empty", "bot-remove"]) assert(seen.keys.has(key), key);
    none(seen, /^skill|builtin|toggle/, "no switches to understand first");
    assert.doesNotMatch(seen.text, /Kemampuan bawaan|Built-in/);
    await desk.screen("face", ["bot-1", rest(0.4), "bot-profile", rest(0.6), "bot-animal-cat", "bot-create", rest(0.6)]);
    assert.equal(desk.db((db) => db.prepare("SELECT animal FROM bots WHERE id=1").get().animal), "cat");
    await desk.screen("asked", ["bot-1", ...send("halo")]);
    assert(ai.calls.at(-1).system.includes("Pantau kas harian"));
    ai.close();
  },
};
function chatOf(desk) {
  return JSON.parse(desk.get("native.chats")).chats[0].id;
}
try {
  await run("Request test", parts);
} finally {
  parts.folder.clean?.();
}
