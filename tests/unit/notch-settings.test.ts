import { describe, expect, it } from "vitest";
import {
  DEFAULT_NOTCH_SETTINGS,
  NOTCH_TABS,
  parseNotchSettings,
  pillState,
} from "@/renderer/lib/notch-settings";

const base = {
  settings: DEFAULT_NOTCH_SETTINGS,
  overdue: 0,
  dueToday: 0,
  focusRunning: false,
  focusPhase: "focus" as const,
  focusTimer: "24:10",
  unreadNotifs: 0,
  lyric: null,
  time: "09:30",
};

describe("pillState", () => {
  it("punya sembilan tab", () => {
    expect(NOTCH_TABS).toHaveLength(9);
  });

  it("mengikuti prioritas terlambat, fokus, pesan, agenda, lirik, jam", () => {
    const busy = {
      ...base,
      overdue: 2,
      dueToday: 3,
      focusRunning: true,
      unreadNotifs: 2,
      lyric: "la la",
    };
    expect(pillState(busy)).toEqual({ kind: "overdue", text: "2 overdue" });
    expect(pillState({ ...busy, overdue: 0 }).kind).toBe("focus");
    expect(
      pillState({ ...busy, overdue: 0, focusPhase: "break" as const }).kind,
    ).toBe("break");
    expect(pillState({ ...busy, overdue: 0, focusRunning: false })).toEqual({
      kind: "notif",
      text: "2 new",
    });
    expect(
      pillState({ ...busy, overdue: 0, focusRunning: false, unreadNotifs: 0 })
        .kind,
    ).toBe("agenda");
    expect(pillState({ ...base, lyric: "la la" }).kind).toBe("lyric");
    expect(pillState(base)).toEqual({ kind: "idle", text: "09:30" });
  });

  it("menghormati pengaturan yang dimatikan", () => {
    const settings = { ...DEFAULT_NOTCH_SETTINGS, pillOverdue: false };
    expect(pillState({ ...base, settings, overdue: 4 }).kind).toBe("idle");
    const noNotifs = { ...DEFAULT_NOTCH_SETTINGS, pillNotifs: false };
    expect(
      pillState({ ...base, settings: noNotifs, unreadNotifs: 3 }).kind,
    ).toBe("idle");
  });
});

describe("parseNotchSettings", () => {
  it("kembali ke bawaan untuk data rusak", () => {
    expect(parseNotchSettings(null)).toEqual(DEFAULT_NOTCH_SETTINGS);
    expect(parseNotchSettings("{x")).toEqual(DEFAULT_NOTCH_SETTINGS);
    expect(
      parseNotchSettings('{"style":"glass","autoHide":false}'),
    ).toMatchObject({ style: "glass", behavior: "always" });
    expect(parseNotchSettings('{"style":"neon"}')).toMatchObject({
      style: "bar",
      behavior: "dodge",
    });
    expect(parseNotchSettings('{"behavior":"hide"}').behavior).toBe("hide");
    expect(parseNotchSettings('{"defaultTab":42}').defaultTab).toBe(0);
    expect(
      parseNotchSettings('{"defaultTab":5,"pillLyrics":false}'),
    ).toMatchObject({ defaultTab: 5, pillLyrics: false, pillFocus: true });
  });
});

describe("notch size", () => {
  it("keeps a listed size and falls back to 100% otherwise", () => {
    expect(parseNotchSettings(JSON.stringify({ size: 1.4 })).size).toBe(1.4);
    expect(parseNotchSettings(JSON.stringify({ size: 9 })).size).toBe(1);
    expect(parseNotchSettings("{}").size).toBe(1);
  });
});
