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

  it("keeps plain titles unchanged", () => {
    expect(parseQuickAddTask("Read specs").title).toBe("Read specs");
    expect(parseQuickAddTask("Read specs").dueDate).toBeNull();
  });
});
