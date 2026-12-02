import { describe, expect, it } from "vitest";
import { parseQuickAddTask } from "@/renderer/lib/task-quick-add";

describe("parseQuickAddTask", () => {
  it("parses Indonesian date, priority, and recurrence", () => {
    const parsed = parseQuickAddTask(
      "Follow up invoice besok prioritas tinggi tiap minggu",
    );
    expect(parsed.title).toBe("Follow up invoice");
    expect(parsed.priority).toBe("high");
    expect(parsed.recurrence).toBe("weekly");
    expect(parsed.dueDate).not.toBeNull();
  });

  it("parses weekday and urgent priority", () => {
    const parsed = parseQuickAddTask("Ship release monday urgent");
    expect(parsed.title).toBe("Ship release");
    expect(parsed.priority).toBe("urgent");
    expect(parsed.dueDate).not.toBeNull();
  });

  it("parses clock time with weekday and repeat wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Prepare investor update Friday 14:00 priority high repeat weekly",
      now,
    );
    expect(parsed.title).toBe("Prepare investor update");
    expect(parsed.priority).toBe("high");
    expect(parsed.recurrence).toBe("weekly");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(14);
    expect(new Date((parsed.dueDate ?? 0) * 1000).getMinutes()).toBe(0);
  });

  it("does not treat plain numbers as times", () => {
    const parsed = parseQuickAddTask("Review task 2");
    expect(parsed.title).toBe("Review task 2");
    expect(parsed.dueDate).toBeNull();
  });

  it("keeps scanning after plain numbers until an explicit time", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Review chapter 2 at 3pm", now);
    expect(parsed.title).toBe("Review chapter 2");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("does not treat dotted version numbers as times", () => {
    const parsed = parseQuickAddTask("Check 2.15.0 release");
    expect(parsed.title).toBe("Check 2.15.0 release");
    expect(parsed.dueDate).toBeNull();
  });

  it("ignores sentence-ending punctuation after explicit times", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Send report at 3pm.", now);
    expect(parsed.title).toBe("Send report");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("removes the exact dotted time occurrence instead of a matching version", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Deploy version 2.15.0 tomorrow 2.15",
      now,
    );
    expect(parsed.title).toBe("Deploy version 2.15.0");
    const due = new Date((parsed.dueDate ?? 0) * 1000);
    expect(due.getHours()).toBe(2);
    expect(due.getMinutes()).toBe(15);
  });

  it("prefers an explicit later time over a dotted version number", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Deploy version 2.15. tomorrow at 3pm",
      now,
    );
    expect(parsed.title).toBe("Deploy version 2.15.");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("does not parse a dotted number next to version wording as a time", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Deploy version 2.15. tomorrow", now);
    expect(parsed.title).toBe("Deploy version 2.15.");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(12);
  });
  it("preserves leading periods in plain technical titles", () => {
    expect(parseQuickAddTask(".NET upgrade").title).toBe(".NET upgrade");
    expect(parseQuickAddTask(".env").title).toBe(".env");
  });

  it("keeps explicit times after version wording and date removal", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Deploy the new version tomorrow at 3pm",
      now,
    );
    expect(parsed.title).toBe("Deploy the new version");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("prefers marked times over street address numbers", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Meet tomorrow 3pm at 5 Main Street", now);
    expect(parsed.title).toBe("Meet at 5 Main Street");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("removes comma separators left by scheduling phrases", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Send report, tomorrow", now);
    expect(parsed.title).toBe("Send report");
    expect(parsed.dueDate).not.toBeNull();
  });

  it("does not treat recording timestamps as deadlines", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Review footage from timestamp 1:30 tomorrow at 9",
      now,
    );
    expect(parsed.title).toBe("Review footage from timestamp 1:30");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("keeps clock times over house numbers in street addresses", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Meet tomorrow 14:30 at 5 Main Street",
      now,
    );
    expect(parsed.title).toBe("Meet at 5 Main Street");
    const due = new Date((parsed.dueDate ?? 0) * 1000);
    expect(due.getHours()).toBe(14);
    expect(due.getMinutes()).toBe(30);
  });

  it("accepts explicit times after chapter wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Read the next chapter at 9 tomorrow",
      now,
    );
    expect(parsed.title).toBe("Read the next chapter");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("does not treat dash-separated locations as street addresses", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Meet tomorrow at 9 - Main Street", now);
    expect(parsed.title).toBe("Meet - Main Street");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("prefers later explicit deadlines over footage offsets", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Review footage from 1:30 tomorrow at 9",
      now,
    );
    expect(parsed.title).toBe("Review footage from 1:30");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("does not treat bare dotted chapter numbers as times", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Read chapter 2.15 tomorrow", now);
    expect(parsed.title).toBe("Read chapter 2.15");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(12);
  });

  it("does not treat prefixed recording timestamps as deadlines", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Review timestamp at 1:30 in the recording tomorrow at 9",
      now,
    );
    expect(parsed.title).toBe("Review timestamp at 1:30 in the recording");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("parses Indonesian dotted times before dates", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Kirim laporan 14.30 besok", now);
    expect(parsed.title).toBe("Kirim laporan");
    const due = new Date((parsed.dueDate ?? 0) * 1000);
    expect(due.getHours()).toBe(14);
    expect(due.getMinutes()).toBe(30);
  });

  it("accepts explicit deadlines after version wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Deploy the new version at 3pm", now);
    expect(parsed.title).toBe("Deploy the new version");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(15);
  });

  it("does not treat payment amounts or section numbers as deadlines", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const amount = parseQuickAddTask("Pay $12.30 tomorrow", now);
    expect(amount.title).toBe("Pay $12.30");
    expect(new Date((amount.dueDate ?? 0) * 1000).getHours()).toBe(12);
    const section = parseQuickAddTask("Read section 2.15 tomorrow", now);
    expect(section.title).toBe("Read section 2.15");
    expect(new Date((section.dueDate ?? 0) * 1000).getHours()).toBe(12);
  });

  it("accepts marked times after chapter wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask("Read the next chapter 9pm tomorrow", now);
    expect(parsed.title).toBe("Read the next chapter");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(21);
  });

  it("does not treat prefixed version targets as times", () => {
    const parsed = parseQuickAddTask("Keep version at 2.15");
    expect(parsed.title).toBe("Keep version at 2.15");
    expect(parsed.dueDate).toBeNull();
  });

  it("accepts explicit colon deadlines after chapter wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Read the next chapter at 14:30 tomorrow",
      now,
    );
    expect(parsed.title).toBe("Read the next chapter");
    const due = new Date((parsed.dueDate ?? 0) * 1000);
    expect(due.getHours()).toBe(14);
    expect(due.getMinutes()).toBe(30);
  });

  it("accepts marked dotted deadlines after version wording", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Deploy the new version at 3.30pm tomorrow",
      now,
    );
    expect(parsed.title).toBe("Deploy the new version");
    const due = new Date((parsed.dueDate ?? 0) * 1000);
    expect(due.getHours()).toBe(15);
    expect(due.getMinutes()).toBe(30);
  });

  it("does not treat playback offsets as deadlines", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Review episode at 12:30 in the recording tomorrow at 9",
      now,
    );
    expect(parsed.title).toBe("Review episode at 12:30 in the recording");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });

  it("does not treat AM/PM terminology as a time marker", () => {
    const parsed = parseQuickAddTask("Test version 2.15 AM/PM formatting");
    expect(parsed.title).toBe("Test version 2.15 AM/PM formatting");
    expect(parsed.dueDate).toBeNull();
  });

  it("does not mistake video call deadlines for playback offsets", () => {
    const now = new Date(2026, 11, 1, 9, 0, 0);
    const parsed = parseQuickAddTask(
      "Join tomorrow at 9 am in the video call",
      now,
    );
    expect(parsed.title).toBe("Join in the video call");
    expect(new Date((parsed.dueDate ?? 0) * 1000).getHours()).toBe(9);
  });
  it("keeps plain titles unchanged", () => {
    expect(parseQuickAddTask("Read specs").title).toBe("Read specs");
    expect(parseQuickAddTask("Read specs").dueDate).toBeNull();
  });
});
