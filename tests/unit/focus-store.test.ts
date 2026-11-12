import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  BREAK_SECONDS,
  FOCUS_SECONDS,
  focusRemaining,
  focusTotal,
} from "@/renderer/stores/focus-store";

describe("focus timer helpers", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
  });

  it("menghitung sisa waktu yang dibulatkan ke atas", () => {
    expect(focusRemaining({ running: true, endsAt: Date.now() + 1_500 })).toBe(
      2,
    );
    expect(focusRemaining({ running: false, endsAt: Date.now() + 1_500 })).toBe(
      0,
    );
  });

  it("mengembalikan durasi sesuai fase", () => {
    expect(focusTotal({ phase: "focus" })).toBe(FOCUS_SECONDS);
    expect(focusTotal({ phase: "break" })).toBe(BREAK_SECONDS);
  });

  it("tidak menghasilkan waktu negatif", () => {
    expect(focusRemaining({ running: true, endsAt: Date.now() - 1 })).toBe(0);
  });
});
