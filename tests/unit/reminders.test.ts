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
    expect(new Date(next).getDate()).toBe(1);
    expect(new Date(next).getHours()).toBe(9);
  });

  it("keeps the original month day after short months", () => {
    const jan31 = new Date(2026, 0, 31, 9, 0).getTime();
    const feb28 = new Date(2026, 1, 28, 10, 0).getTime();
    const march = nextReminderAt(jan31, "monthly", feb28);
    expect(new Date(march).getMonth()).toBe(2);
    expect(new Date(march).getDate()).toBe(31);
  });

  it("moves weekday reminders off weekends", () => {
    const saturday = new Date(2026, 11, 5, 10, 0).getTime();
    const reminder = parseReminder("09.00 stand-up tiap hari kerja", saturday);
    expect(new Date(reminder.at ?? 0).getDay()).toBe(1);
  });

  it("parses weekend reminders and keeps occurrences on weekends", () => {
    const friday = new Date(2026, 11, 4, 10, 0).getTime();
    const reminder = parseReminder("09.00 meal prep tiap weekend", friday);
    expect(reminder.recurrence).toBe("weekend");
    expect([0, 6]).toContain(new Date(reminder.at ?? 0).getDay());
    const next = nextReminderAt(reminder.at ?? 0, "weekend", friday);
    expect([0, 6]).toContain(new Date(next).getDay());
  });

  it("advances weekly reminders one week at a time", () => {
    const monday = new Date(2026, 11, 7, 9, 0).getTime();
    const oneWeekLater = new Date(2026, 11, 14, 9, 0).getTime();
    const next = nextReminderAt(monday, "weekly", oneWeekLater);
    expect(new Date(next).getDate()).toBe(21);
  });

  it("keeps a future first occurrence when calculating from before it", () => {
    const tomorrow = new Date(2026, 11, 2, 9, 0).getTime();
    const before = new Date(2026, 11, 1, 8, 0).getTime();
    expect(nextReminderAt(tomorrow, "daily", before)).toBe(tomorrow);
  });

  it("keeps reminders without a time untimed", () => {
    expect(parseReminder("buy 2 cables", now)).toEqual({
      text: "buy 2 cables",
    });
    expect(isDue({ id: 1, text: "x" }, now)).toBe(false);
    expect(isDue({ id: 1, text: "x", at: now - 1 }, now)).toBe(true);
  });
});
