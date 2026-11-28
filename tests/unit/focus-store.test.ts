import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  BREAK_SECONDS,
  FOCUS_SECONDS,
  focusRemaining,
  focusTotal,
  useFocusStore,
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

  it("mengejar fase yang terlewat tanpa mengulang dari waktu sekarang", () => {
    const overdue = 10_000;
    useFocusStore.setState({
      phase: "focus",
      running: true,
      endsAt: Date.now() - BREAK_SECONDS * 1000 - overdue,
      rounds: 0,
    });

    useFocusStore.getState().tick();

    const state = useFocusStore.getState();
    expect(state.phase).toBe("focus");
    expect(state.rounds).toBe(1);
    expect(state.endsAt).toBeGreaterThan(Date.now());
    expect(state.endsAt).toBeLessThanOrEqual(
      Date.now() + (FOCUS_SECONDS - 10) * 1000,
    );
  });
});
