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

describe("jeda timer fokus", () => {
  it("mempertahankan sisa waktu lalu melanjutkannya", async () => {
    const { useFocusStore, focusDisplay } = await import(
      "@/renderer/stores/focus-store"
    );
    const store = useFocusStore.getState();
    store.reset();
    store.start();
    useFocusStore.setState({ endsAt: Date.now() + 600_000 });
    useFocusStore.getState().pause();
    const paused = useFocusStore.getState();
    expect(paused.running).toBe(false);
    expect(paused.pausedRemaining).toBe(600);
    expect(focusDisplay(paused)).toBe(600);
    useFocusStore.getState().start();
    const resumed = useFocusStore.getState();
    expect(resumed.pausedRemaining).toBeNull();
    expect(focusDisplay(resumed)).toBeGreaterThan(598);
    expect(focusDisplay(resumed)).toBeLessThanOrEqual(600);
    useFocusStore.getState().reset();
  });

  it("berhenti saat waktu habis, tidak lanjut sendiri ke fase berikutnya", async () => {
    const { useFocusStore, focusDisplay } = await import(
      "@/renderer/stores/focus-store"
    );
    useFocusStore.getState().reset();
    useFocusStore.getState().start();
    useFocusStore.setState({ endsAt: Date.now() - 1 });
    useFocusStore.getState().tick();
    const ended = useFocusStore.getState();
    expect(ended.running).toBe(false);
    expect(ended.endsAt).toBeNull();
    expect(ended.phase).toBe("break");
    expect(focusDisplay(ended)).toBe(ended.breakSeconds);
    useFocusStore.getState().tick();
    expect(useFocusStore.getState().phase).toBe("break");
    useFocusStore.getState().reset();
  });
});
