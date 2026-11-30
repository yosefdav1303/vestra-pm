export type Reminder = { id: number; text: string; at?: number };

export const SNOOZE_MS = 10 * 60_000;

/**
 * "14:30 call the client" → pengingat pukul 14:30. Jam yang sudah lewat hari
 * ini jatuh ke besok. Tanpa jam, pengingat tidak punya waktu.
 */
export function parseReminder(
  input: string,
  now: number,
): Omit<Reminder, "id"> {
  const match = input.match(/(?:^|\s)([01]?\d|2[0-3])[:.]([0-5]\d)(?=\s|$)/);
  if (!match) return { text: input.trim() };
  const text = input.replace(match[0], " ").replace(/\s+/g, " ").trim();
  const at = new Date(now);
  at.setHours(Number(match[1]), Number(match[2]), 0, 0);
  if (at.getTime() <= now) at.setDate(at.getDate() + 1);
  return { text: text || input.trim(), at: at.getTime() };
}

export const isDue = (reminder: Reminder, now: number): boolean =>
  reminder.at !== undefined && reminder.at <= now;
