import { describe, expect, it } from "vitest";
import {
  noteAncestors,
  noteDescendantIds,
  noteTree,
} from "@/renderer/lib/notes-tree";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  focusStats,
  formatDuration,
  formatTimer,
  monthGrid,
} from "@/renderer/lib/planning";
import { parseCustomTemplates } from "@/renderer/lib/templates";

const note = (id: number, parentId: number | null, updatedAt = id) => ({
  id,
  title: `n${id}`,
  parentId,
  updatedAt,
});

describe("noteTree", () => {
  it("mengurutkan depth-first dan tidak membuang note yatim", () => {
    const rows = noteTree([note(1, null), note(2, 1), note(3, 2), note(4, 99)]);
    expect(rows.map((row) => [row.note.id, row.depth])).toEqual([
      [4, 0],
      [1, 0],
      [2, 1],
      [3, 2],
    ]);
  });

  it("tetap menampilkan semua note walau datanya bersiklus", () => {
    const rows = noteTree([note(1, 2), note(2, 1)]);
    expect(rows.map((row) => row.note.id).sort()).toEqual([1, 2]);
  });

  it("menghitung leluhur dan turunan", () => {
    const notes = [note(1, null), note(2, 1), note(3, 2), note(4, null)];
    expect(noteAncestors(notes, 3).map((item) => item.id)).toEqual([1, 2]);
    expect([...noteDescendantIds(notes, 1)].sort()).toEqual([2, 3]);
    expect(noteDescendantIds(notes, 4).size).toBe(0);
  });
});

describe("bucketTasks", () => {
  it("memisahkan terlambat, hari ini, berikutnya, dan tanpa tempo", () => {
    const now = new Date(2026, 0, 15, 10);
    const start = dayStart(now);
    const buckets = bucketTasks(
      [
        { id: 1, status: "todo", dueDate: start - 1 },
        { id: 2, status: "todo", dueDate: start + 100 },
        { id: 3, status: "todo", dueDate: start + DAY_SECS },
        { id: 4, status: "todo", dueDate: null },
        { id: 5, status: "done", dueDate: start - 1 },
        { id: 6, status: "cancelled", dueDate: start + 100 },
      ],
      now,
    );
    expect(buckets.overdue.map((task) => task.id)).toEqual([1]);
    expect(buckets.today.map((task) => task.id)).toEqual([2]);
    expect(buckets.upcoming.map((task) => task.id)).toEqual([3]);
    expect(buckets.unscheduled.map((task) => task.id)).toEqual([4]);
  });
});

describe("monthGrid", () => {
  it("menghasilkan 42 sel yang mulai hari Senin", () => {
    const cells = monthGrid(2026, 1);
    expect(cells).toHaveLength(42);
    expect(new Date(cells[0].unix * 1000).getDay()).toBe(1);
    expect(cells.filter((cell) => cell.inMonth)).toHaveLength(28);
  });
});

describe("focusStats", () => {
  it("menjumlahkan hari ini dan menghitung streak", () => {
    const now = new Date(2026, 0, 15, 18);
    const at = (back: number) =>
      Math.floor(new Date(2026, 0, 15 - back, 9).getTime() / 1000);
    const stats = focusStats(
      [
        { startedAt: at(0), seconds: 1500 },
        { startedAt: at(0) + 3600, seconds: 600 },
        { startedAt: at(1), seconds: 1500 },
        { startedAt: at(3), seconds: 1500 },
      ],
      now,
    );
    expect(stats.todaySeconds).toBe(2100);
    expect(stats.todayCount).toBe(2);
    expect(stats.streak).toBe(2);
    expect(stats.week).toHaveLength(7);
    expect(stats.week[6].seconds).toBe(2100);
    expect(stats.totalSeconds).toBe(5100);
  });

  it("hari ini yang kosong tidak memutus streak kemarin", () => {
    const now = new Date(2026, 0, 15, 8);
    const yesterday = Math.floor(new Date(2026, 0, 14, 9).getTime() / 1000);
    expect(
      focusStats([{ startedAt: yesterday, seconds: 1500 }], now).streak,
    ).toBe(1);
    expect(focusStats([], now).streak).toBe(0);
  });
});

describe("format", () => {
  it("memformat durasi dan timer", () => {
    expect(formatDuration(1500)).toBe("25m");
    expect(formatDuration(4500)).toBe("1j 15m");
    expect(formatDuration(7200)).toBe("2j");
    expect(formatTimer(65)).toBe("01:05");
    expect(formatTimer(-3)).toBe("00:00");
  });
});

describe("parseCustomTemplates", () => {
  it("mengabaikan data rusak", () => {
    expect(parseCustomTemplates(null)).toEqual([]);
    expect(parseCustomTemplates("{oops")).toEqual([]);
    expect(parseCustomTemplates('[{"id":1}]')).toEqual([]);
    expect(
      parseCustomTemplates('[{"id":"a","name":"A","body":"x"}]')[0],
    ).toMatchObject({ id: "a", name: "A", body: "x", builtin: false });
  });
});
