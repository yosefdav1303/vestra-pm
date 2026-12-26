// A reminder from typing it to closing its card in the Notch.
// Build with `--features dev-install` first.
import assert from "node:assert/strict";
import { Desk, rest, run } from "./fake-ai/desk.mjs";

const seconds = () => Math.floor(Date.now() / 1000);
const read = (desk) => JSON.parse(desk.get("notch.reminders") ?? "[]");
const save = (desk, items) => desk.set("notch.reminders", JSON.stringify(items));
const NOTCH = { page: ["notch"], size: null };

const seed = await Desk.fresh("reminders");
const parts = {
  /** The words typed on Home carry their own day and time. */
  async typed() {
    const at = seed.copy("typed");
    await at.screen("home", ["home-capture", { paste: "/ingat Bayar pajak 28 desember jam 9" }, { type: "key", name: "Enter" }], { page: ["home"] });
    const [made] = read(at);
    const day = new Date(made.at * 1000);
    assert.equal(made.text, "Bayar pajak 28 desember jam 9");
    assert.deepEqual([day.getMonth(), day.getDate(), day.getHours(), day.getMinutes()], [11, 28, 9, 0]);
    assert(day > new Date());
  },
  /** The card comes at its time, not before, and stays over a restart. */
  async comes() {
    const at = seed.copy("comes");
    save(at, [{ id: 5, text: "Telepon Pak Budi", at: seconds() + 3600, once: true }]);
    assert(!(await at.screen("before", [rest(1.5)], NOTCH)).keys.has("notch-alert"), "not before its time");
    save(at, [{ id: 5, text: "Telepon Pak Budi", at: seconds(), once: true }]);
    const seen = await at.screen("at-its-time", [rest(2)], NOTCH);
    for (const key of ["notch-alert", "notch-alert-snooze", "notch-alert-close"]) assert(seen.keys.has(key), key);
    assert.match(seen.text, /Telepon Pak Budi/);
    assert.match(seen.text, /Tunda 10 menit/);
    const again = await at.screen("after-a-restart", [rest(2)], { ...NOTCH, lang: "en" });
    assert(again.keys.has("notch-alert"), "it stays until it is closed");
    assert.match(again.text, /Snooze 10 min/);
    // The panel shows it below the page.
    const open = await at.screen("open", [rest(2)], { page: ["notch", "open"], size: null });
    assert(open.keys.has("notch-tab-0") && open.keys.has("notch-alert-close"));
    const closed = await at.screen("closed", [rest(2), "notch-alert-close", rest(1)], NOTCH);
    assert(!closed.keys.has("notch-alert"));
    assert.deepEqual(read(at), []);
    assert(!(await at.screen("gone", [rest(2)], NOTCH)).keys.has("notch-alert"));
  },
  /** Setting it aside, and several at once. */
  async several() {
    const at = seed.copy("several");
    const now = seconds();
    save(at, [
      { id: 1, text: "Bayar sewa gudang di Cikarang sebelum kantor pengelolanya tutup sore ini", at: now - 90000, once: true },
      { id: 2, text: "Minum obat", at: now - 20, once: true },
    ]);
    const first = await at.screen("two", [rest(2)], NOTCH);
    assert.match(first.text, /Minum obat/);
    assert.match(first.text, /\+1/);
    const later = await at.screen("snoozed", [rest(2), "notch-alert-snooze", rest(1)], NOTCH);
    assert.match(later.text, /Bayar sewa gudang/);
    assert.doesNotMatch(later.text, /Minum obat/);
    const moved = read(at).find((item) => item.id === 2);
    assert(Math.abs(moved.at - seconds() - 600) < 30, "ten minutes later");
  },
  /** A report of Vestra Bot uses the same card. */
  async report() {
    const at = seed.copy("report");
    await at.screen("bots", [rest(1)]);
    at.db((db) => db.prepare("INSERT INTO bot_runs(bot,title,body,at,status,mark,card) VALUES(0,?,?,?,'pending',1,1)")
      .run("Kurs dan harga emas · Sen 09:00", "Dolar naik.", Date.now()));
    const seen = await at.screen("waits", [rest(2)], NOTCH);
    assert.match(seen.text, /Kurs dan harga emas/);
    assert(seen.keys.has("notch-alert-open") && !seen.keys.has("notch-alert-snooze"));
    const closed = await at.screen("report-closed", [rest(2), "notch-alert-close", rest(1)], NOTCH);
    assert(!closed.keys.has("notch-alert"));
    assert.deepEqual({ ...at.db((db) => db.prepare("SELECT mark,card FROM bot_runs").get()) }, { mark: 1, card: 0 });
    const bot = await at.screen("still-new", [rest(1)]);
    assert.match(bot.text, /Kurs dan harga emas/, "closing the card does not call it read");
  },
};
await run("Reminder test", parts);
