import { create } from "zustand";

export type FocusPhase = "focus" | "break";

export const FOCUS_SECONDS = 25 * 60;
export const BREAK_SECONDS = 5 * 60;

const STORAGE_KEY = "vestra.focus.timer";

type Persisted = {
  phase: FocusPhase;
  endsAt: number | null;
  running: boolean;
  rounds: number;
};

type FocusState = Persisted & {
  start: () => void;
  pause: () => void;
  reset: () => void;
  toggle: () => void;
  skip: () => void;
  /** Dipanggil tiap detik oleh timer UI untuk memutar fase. */
  tick: () => void;
};

const EMPTY: Persisted = {
  phase: "focus",
  endsAt: null,
  running: false,
  rounds: 0,
};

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

function durationFor(phase: FocusPhase): number {
  return phase === "focus" ? FOCUS_SECONDS : BREAK_SECONDS;
}

export const useFocusStore = create<FocusState>((set, get) => ({
  ...read(),

  start: () => {
    const current = get();
    const next: Persisted = {
      ...current,
      running: true,
      endsAt: Date.now() + durationFor(current.phase) * 1000,
    };
    set(next);
  },

  pause: () => {
    const current = get();
    set({ ...current, running: false, endsAt: null });
  },

  reset: () => {
    set({ phase: "focus", endsAt: null, running: false, rounds: get().rounds });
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
    set({
      ...current,
      phase,
      endsAt: current.running ? Date.now() + durationFor(phase) * 1000 : null,
      rounds: current.rounds + (current.phase === "focus" ? 1 : 0),
    });
  },

  tick: () => {
    const current = get();
    if (!current.running || current.endsAt === null) return;

    const now = Date.now();
    let phase = current.phase;
    let endsAt = current.endsAt;
    let rounds = current.rounds;

    while (endsAt !== null && now >= endsAt) {
      const completed = phase;
      phase = completed === "focus" ? "break" : "focus";
      rounds += completed === "focus" ? 1 : 0;
      endsAt += durationFor(phase) * 1000;
    }

    if (phase !== current.phase || endsAt !== current.endsAt) {
      set({ ...current, phase, endsAt, rounds });
    }
  },
}));

// Jendela notch dan jendela utama berdiri sendiri, jadi state disimpan di
// localStorage dan disinkronkan lewat event `storage`.
let syncing = false;

useFocusStore.subscribe((state) => {
  if (syncing) return;
  const { phase, endsAt, running, rounds } = state;
  write({ phase, endsAt, running, rounds });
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

export function focusTotal(state: { phase: FocusPhase }): number {
  return durationFor(state.phase);
}
