import { describe, expect, it } from "vitest";
import { isDue, nextReminderAt, parseReminder } from "@/renderer/lib/reminders";

describe("reminders", () => {
  const now = new Date(2026, 10, 30, 10, 0).getTime();

  it("reads a time and removes it from the text", () => {
    const reminder = parseReminder("14:30 call the client", now);
    expect(reminder.text).toBe("call the client");
    expect(new Date(reminder.at ?? 0).getHours()).toBe(14);
    expect(new Date(reminder.at ?? 0).getDate()).toBe(30);
  });

  it("moves a time that already passed to tomorrow", () => {
    const reminder = parseReminder("stand-up 09.15", now);
    expect(reminder.text).toBe("stand-up");
    expect(new Date(reminder.at ?? 0).getDate()).toBe(1);
  });

  it("parses Indonesian recurrence and rolls the next occurrence", () => {
    const reminder = parseReminder("09.15 stand-up tiap hari", now);
    expect(reminder.text).toBe("stand-up");
    expect(reminder.recurrence).toBe("daily");
    const next = nextReminderAt(reminder.at ?? 0, "daily", now);
    expect(new Date(next).getDate()).toBe(2);
    expect(new Date(next).getHours()).toBe(9);
  });

  it("keeps reminders without a time untimed", () => {
    expect(parseReminder("buy 2 cables", now)).toEqual({
      text: "buy 2 cables",
    });
    expect(isDue({ id: 1, text: "x" }, now)).toBe(false);
    expect(isDue({ id: 1, text: "x", at: now - 1 }, now)).toBe(true);
  });
});
