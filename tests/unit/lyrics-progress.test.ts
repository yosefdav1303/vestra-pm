import { describe, expect, it } from "vitest";
import { activeLyricIndex, fallbackLyrics } from "@/renderer/notch";

describe("live lyrics", () => {
  it("selects the current synced line from playback position", () => {
    const lyrics = [
      { time: 0, text: "First" },
      { time: 12, text: "Second" },
      { time: 24, text: "Third" },
    ];

    expect(activeLyricIndex(23, lyrics)).toBe(1);
    expect(activeLyricIndex(24, lyrics)).toBe(2);
  });

  it("spaces plain lyrics across the track duration", () => {
    expect(fallbackLyrics(["First", "Second", "Third"], 90)).toEqual([
      { time: 0, text: "First" },
      { time: 30, text: "Second" },
      { time: 60, text: "Third" },
    ]);
  });
});
