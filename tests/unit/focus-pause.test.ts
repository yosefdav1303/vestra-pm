import { beforeEach, describe, expect, it, vi } from "vitest";

const addFocusSession = vi.fn(() => Promise.resolve());
vi.mock("@/renderer/lib/ipc/focus", () => ({ addFocusSession }));

describe("sesi fokus yang dijeda", () => {
  beforeEach(() => {
    addFocusSession.mockClear();
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T23:50:00Z"));
  });

  it("mencatat waktu yang sudah dijalani dengan jam mulai asli", async () => {
    const { useFocusStore } = await import("@/renderer/stores/focus-store");
    const store = () => useFocusStore.getState();
    store().reset();
    store().setTask({ id: 7, title: "Tulis laporan" });
    store().start();
    const startedAt = Math.floor(Date.now() / 1000);

    vi.advanceTimersByTime(5 * 60_000);
    store().pause();
    // Jeda melewati tengah malam tidak boleh menggeser jam mulai.
    vi.advanceTimersByTime(30 * 60_000);
    store().start();
    vi.advanceTimersByTime(60_000);
    store().pause();
    store().skip();

    expect(addFocusSession).toHaveBeenCalledTimes(1);
    expect(addFocusSession).toHaveBeenCalledWith(7, startedAt, 360);
    expect(store().phase).toBe("break");
    expect(store().pausedRemaining).toBeNull();
  });

  it("mencatat sesi terjeda saat pindah ke task lain", async () => {
    const { useFocusStore } = await import("@/renderer/stores/focus-store");
    const store = () => useFocusStore.getState();
    store().reset();
    store().setTask({ id: 7, title: "Tulis laporan" });
    store().start();
    const startedAt = Math.floor(Date.now() / 1000);
    vi.advanceTimersByTime(2 * 60_000);
    store().pause();
    store().startTask({ id: 8, title: "Review" });

    expect(addFocusSession).toHaveBeenCalledWith(7, startedAt, 120);
    expect(store().taskId).toBe(8);
    expect(store().running).toBe(true);
  });
});
