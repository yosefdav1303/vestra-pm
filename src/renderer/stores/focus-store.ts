import { create } from "zustand";
import { addFocusSession } from "@/renderer/lib/ipc/focus";

export type FocusPhase = "focus" | "break";

export const FOCUS_SECONDS = 25 * 60;
export const BREAK_SECONDS = 5 * 60;

const STORAGE_KEY = "vestra.focus.timer";

type Persisted = {
  phase: FocusPhase;
  endsAt: number | null;
  running: boolean;
  rounds: number;
  /** Task yang sedang dikerjakan; null berarti sesi bebas. */
  taskId: number | null;
  taskTitle: string;
  focusSeconds: number;
  breakSeconds: number;
  /** Sisa detik saat dijeda; null bila fase belum dimulai. */
  pausedRemaining: number | null;
  /** Epoch ms saat fase ini pertama dimulai; tidak bergeser oleh jeda. */
  startedAt: number | null;
  /** Fase yang baru saja habis waktunya; null setelah ditanggapi. */
  ended: FocusPhase | null;
  /** Timer dijeda otomatis karena komputer dikunci. */
  lockPaused: boolean;
};

export const FOCUS_RECORDED_EVENT = "vestra:focus-recorded";

type FocusState = Persisted & {
  start: () => void;
  setTask: (task: { id: number; title: string } | null) => void;
  setPreset: (focusMinutes: number, breakMinutes: number) => void;
  /** Mulai sesi fokus baru untuk task; sesi berjalan dicatat ke task lama. */
  startTask: (task: { id: number; title: string }) => void;
  pause: () => void;
  reset: () => void;
  toggle: () => void;
  skip: () => void;
  dismissEnded: () => void;
  /** Komputer dikunci atau dibuka lagi: timer berjalan dijeda lalu dilanjutkan. */
  setLocked: (locked: boolean) => void;
  /** Dipanggil tiap detik oleh timer UI; menghentikan timer saat waktu habis. */
  tick: () => void;
};

const EMPTY: Persisted = {
  phase: "focus",
  endsAt: null,
  running: false,
  rounds: 0,
  taskId: null,
  taskTitle: "",
  focusSeconds: FOCUS_SECONDS,
  breakSeconds: BREAK_SECONDS,
  pausedRemaining: null,
  startedAt: null,
  ended: null,
  lockPaused: false,
};

function seconds(value: unknown, fallback: number): number {
  return typeof value === "number" && value >= 5 && value <= 4 * 3600
    ? Math.round(value)
    : fallback;
}

function read(): Persisted {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...EMPTY };
    const parsed = JSON.parse(raw) as Partial<Persisted>;
    return {
      phase: parsed.phase === "break" ? "break" : "focus",
      endsAt: typeof parsed.endsAt === "number" ? parsed.endsAt : null,
      running: parsed.running === true,
      rounds: typeof parsed.rounds === "number" ? parsed.rounds : 0,
      taskId: typeof parsed.taskId === "number" ? parsed.taskId : null,
      taskTitle: typeof parsed.taskTitle === "string" ? parsed.taskTitle : "",
      focusSeconds: seconds(parsed.focusSeconds, FOCUS_SECONDS),
      breakSeconds: seconds(parsed.breakSeconds, BREAK_SECONDS),
      pausedRemaining:
        typeof parsed.pausedRemaining === "number" && parsed.pausedRemaining > 0
          ? parsed.pausedRemaining
          : null,
      startedAt: typeof parsed.startedAt === "number" ? parsed.startedAt : null,
      ended:
        parsed.ended === "focus" || parsed.ended === "break"
          ? parsed.ended
          : null,
      lockPaused: parsed.lockPaused === true,
    };
  } catch {
    return { ...EMPTY };
  }
}

function write(value: Persisted): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
  } catch {
    // Penyimpanan penuh atau ditolak browser: timer tetap jalan di memori.
  }
}

function durationFor(
  phase: FocusPhase,
  state: { focusSeconds?: number; breakSeconds?: number } = {},
): number {
  return phase === "focus"
    ? (state.focusSeconds ?? FOCUS_SECONDS)
    : (state.breakSeconds ?? BREAK_SECONDS);
}

/**
 * Catat sesi fokus yang selesai. `startedAt` diturunkan dari `endsAt`, jadi
 * jendela utama dan notch menghasilkan nilai yang sama dan backend
 * menyimpannya satu kali.
 */
function record(state: Persisted, elapsed: number): void {
  if (state.phase !== "focus" || elapsed < 60) return;
  const startedAt =
    state.startedAt !== null
      ? Math.floor(state.startedAt / 1000)
      : state.endsAt !== null
        ? Math.floor(state.endsAt / 1000) - state.focusSeconds
        : null;
  if (startedAt === null) return;
  addFocusSession(state.taskId, startedAt, Math.floor(elapsed))
    .then(() => {
      if (typeof window !== "undefined") {
        window.dispatchEvent(new Event(FOCUS_RECORDED_EVENT));
      }
    })
    .catch(() => undefined);
}

/** Detik fokus yang sudah dijalani pada fase ini, termasuk saat dijeda. */
function elapsedFocus(state: Persisted): number {
  if (state.running && state.endsAt !== null) {
    return state.focusSeconds - Math.max(0, (state.endsAt - Date.now()) / 1000);
  }
  return state.pausedRemaining !== null
    ? state.focusSeconds - state.pausedRemaining
    : 0;
}

export const useFocusStore = create<FocusState>((set, get) => ({
  ...read(),

  start: () => {
    const current = get();
    const next: Persisted = {
      ...current,
      running: true,
      ended: null,
      lockPaused: false,
      pausedRemaining: null,
      startedAt:
        current.pausedRemaining !== null && current.startedAt !== null
          ? current.startedAt
          : Date.now(),
      endsAt:
        Date.now() +
        (current.pausedRemaining ?? durationFor(current.phase, current)) * 1000,
    };
    set(next);
  },

  setTask: (task) => {
    set({ taskId: task?.id ?? null, taskTitle: task?.title ?? "" });
  },

  startTask: (task) => {
    const current = get();
    if (
      current.running &&
      current.phase === "focus" &&
      current.taskId === task.id
    ) {
      return;
    }
    record(current, elapsedFocus(current));
    set({
      taskId: task.id,
      taskTitle: task.title,
      phase: "focus",
      running: true,
      ended: null,
      lockPaused: false,
      pausedRemaining: null,
      startedAt: Date.now(),
      endsAt: Date.now() + current.focusSeconds * 1000,
    });
  },

  setPreset: (focusMinutes, breakMinutes) => {
    const current = get();
    const focusSeconds = seconds(focusMinutes * 60, FOCUS_SECONDS);
    const breakSeconds = seconds(breakMinutes * 60, BREAK_SECONDS);
    // Durasi fase yang sedang berjalan tidak berubah: jangan ulang fasenya.
    if (
      durationFor(current.phase, { focusSeconds, breakSeconds }) ===
      durationFor(current.phase, current)
    ) {
      set({ focusSeconds, breakSeconds });
      return;
    }
    // Mengganti durasi mengulang fase berjalan supaya sisa waktu konsisten.
    set({
      focusSeconds,
      breakSeconds,
      pausedRemaining: null,
      startedAt: current.running ? Date.now() : null,
      endsAt: current.running
        ? Date.now() +
          durationFor(current.phase, { focusSeconds, breakSeconds }) * 1000
        : null,
    });
  },

  pause: () => {
    const current = get();
    set({
      ...current,
      running: false,
      lockPaused: false,
      endsAt: null,
      pausedRemaining:
        current.running && current.endsAt !== null
          ? Math.max(1, Math.ceil((current.endsAt - Date.now()) / 1000))
          : current.pausedRemaining,
    });
  },

  reset: () => {
    set({
      phase: "focus",
      endsAt: null,
      running: false,
      pausedRemaining: null,
      startedAt: null,
      ended: null,
      lockPaused: false,
    });
  },

  toggle: () => {
    if (get().running) {
      get().pause();
    } else {
      get().start();
    }
  },

  skip: () => {
    const current = get();
    const phase: FocusPhase = current.phase === "focus" ? "break" : "focus";
    record(current, elapsedFocus(current));
    set({
      ...current,
      phase,
      ended: null,
      lockPaused: false,
      pausedRemaining: null,
      startedAt: current.running ? Date.now() : null,
      endsAt: current.running
        ? Date.now() + durationFor(phase, current) * 1000
        : null,
      rounds: current.rounds + (current.phase === "focus" ? 1 : 0),
    });
  },

  dismissEnded: () => {
    set({ ended: null });
  },

  setLocked: (locked) => {
    const current = get();
    if (locked && current.running) {
      current.pause();
      set({ lockPaused: true });
    } else if (!locked && current.lockPaused) {
      current.start();
    }
  },

  tick: () => {
    const current = get();
    if (!current.running || current.endsAt === null) return;
    if (Date.now() < current.endsAt) return;

    const phase: FocusPhase = current.phase === "focus" ? "break" : "focus";
    record(current, current.focusSeconds);
    // Waktu habis: timer berhenti di fase berikutnya dan menunggu Start.
    set({
      ...current,
      phase,
      running: false,
      ended: current.phase,
      pausedRemaining: null,
      startedAt: null,
      endsAt: null,
      rounds: current.rounds + (current.phase === "focus" ? 1 : 0),
    });
  },
}));

// Jendela notch dan jendela utama berdiri sendiri, jadi state disimpan di
// localStorage dan disinkronkan lewat event `storage`.
let syncing = false;

useFocusStore.subscribe((state) => {
  if (syncing) return;
  const {
    phase,
    endsAt,
    running,
    rounds,
    taskId,
    taskTitle,
    focusSeconds,
    breakSeconds,
    pausedRemaining,
    startedAt,
    ended,
    lockPaused,
  } = state;
  write({
    phase,
    endsAt,
    running,
    rounds,
    taskId,
    taskTitle,
    focusSeconds,
    breakSeconds,
    pausedRemaining,
    startedAt,
    ended,
    lockPaused,
  });
});

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key !== STORAGE_KEY) return;
    syncing = true;
    useFocusStore.setState(read());
    syncing = false;
  });
}

/** Sisa waktu dalam detik; 0 kalau timer tidak berjalan. */
export function focusRemaining(state: {
  running: boolean;
  endsAt: number | null;
}): number {
  if (!state.running || state.endsAt === null) return 0;
  return Math.max(0, Math.ceil((state.endsAt - Date.now()) / 1000));
}

/** Detik yang ditampilkan: sisa berjalan, sisa saat jeda, atau durasi penuh. */
export function focusDisplay(state: {
  running: boolean;
  endsAt: number | null;
  phase: FocusPhase;
  pausedRemaining?: number | null;
  focusSeconds?: number;
  breakSeconds?: number;
}): number {
  if (state.running) return focusRemaining(state);
  return state.pausedRemaining ?? durationFor(state.phase, state);
}

export function focusTotal(state: {
  phase: FocusPhase;
  focusSeconds?: number;
  breakSeconds?: number;
}): number {
  return durationFor(state.phase, state);
}
