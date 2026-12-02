export type ReminderRecurrence =
  | ""
  | "daily"
  | "weekdays"
  | "weekly"
  | "monthly";
export type Reminder = {
  id: number;
  text: string;
  at?: number;
  recurrence?: ReminderRecurrence;
};

export const SNOOZE_MS = 10 * 60_000;

const RECURRENCES: Array<[RegExp, ReminderRecurrence]> = [
  [/\b(every weekday|tiap hari kerja|setiap hari kerja)\b/i, "weekdays"],
  [/\b(every day|daily|tiap hari|setiap hari)\b/i, "daily"],
  [/\b(every week|weekly|tiap minggu|setiap minggu|mingguan)\b/i, "weekly"],
  [/\b(every month|monthly|tiap bulan|setiap bulan|bulanan)\b/i, "monthly"],
];

/** Pisahkan frasa recurrence dari teks pengingat. */
export function parseReminderRecurrence(input: string): {
  text: string;
  recurrence: ReminderRecurrence;
} {
  for (const [pattern, recurrence] of RECURRENCES) {
    if (pattern.test(input)) {
      return {
        text: input.replace(pattern, " ").replace(/\s+/g, " ").trim(),
        recurrence,
      };
    }
  }
  return { text: input.trim(), recurrence: "" };
}

function addMonthsClamped(date: Date, months: number) {
  const day = date.getDate();
  date.setDate(1);
  date.setMonth(date.getMonth() + months);
  const last = new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate();
  date.setDate(Math.min(day, last));
}

/** Occurrence berikutnya setelah `from`, dengan jam menit asal dipertahankan. */
export function nextReminderAt(
  at: number,
  recurrence: ReminderRecurrence | undefined,
  from: number,
): number {
  if (!recurrence) return at;
  const next = new Date(at);
  let guard = 0;
  do {
    if (recurrence === "daily") next.setDate(next.getDate() + 1);
    else if (recurrence === "weekdays") {
      next.setDate(next.getDate() + 1);
      while (next.getDay() === 0 || next.getDay() === 6)
        next.setDate(next.getDate() + 1);
    } else if (recurrence === "weekly") next.setDate(next.getDate() + 7);
    else addMonthsClamped(next, 1);
    guard += 1;
  } while (next.getTime() <= from && guard < 500);
  return next.getTime();
}

/**
 * "14:30 call the client" → pengingat pukul 14:30. Jam yang sudah lewat hari
 * ini jatuh ke besok. Tanpa jam, pengingat tidak punya waktu.
 */
export function parseReminder(
  input: string,
  now: number,
): Omit<Reminder, "id"> {
  const recurring = parseReminderRecurrence(input);
  const match = recurring.text.match(
    /(?:^|\s)([01]?\d|2[0-3])[:.]([0-5]\d)(?=\s|$)/,
  );
  if (!match)
    return {
      text: recurring.text,
      ...(recurring.recurrence ? { recurrence: recurring.recurrence } : {}),
    };
  const text = recurring.text
    .replace(match[0], " ")
    .replace(/\s+/g, " ")
    .trim();
  const at = new Date(now);
  at.setHours(Number(match[1]), Number(match[2]), 0, 0);
  if (at.getTime() <= now) at.setDate(at.getDate() + 1);
  return {
    text: text || recurring.text || input.trim(),
    at: at.getTime(),
    ...(recurring.recurrence ? { recurrence: recurring.recurrence } : {}),
  };
}

export const isDue = (reminder: Reminder, now: number): boolean =>
  reminder.at !== undefined && reminder.at <= now;

export const REMINDERS_KEY = "vestra-notch-reminders";

/** Daftar pengingat bersama (Notch, Home, Calendar) di localStorage. */
export function loadReminders(): Reminder[] {
  try {
    const value = JSON.parse(localStorage.getItem(REMINDERS_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

/** Waktu pengingat dari tanggal "YYYY-MM-DD" dan jam "HH:MM" lokal. */
export function reminderAt(day: string, time: string): number | undefined {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !/^\d{2}:\d{2}$/.test(time))
    return undefined;
  const at = new Date(`${day}T${time}:00`).getTime();
  return Number.isFinite(at) ? at : undefined;
}
