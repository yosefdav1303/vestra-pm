import { describe, expect, it } from "vitest";
import {
  draggedDates,
  pixelsToDays,
  shiftUnix,
} from "@/renderer/lib/timeline-drag";

const noon = (day: number) =>
  Math.floor(new Date(2027, 0, day, 12).getTime() / 1000);

const drag = (
  mode: "move" | "start" | "end",
  start: number | null,
  due: number | null,
  delta: number,
) => ({
  id: 1,
  mode,
  pointerStart: 0,
  laneWidth: 100,
  start,
  due,
  delta,
});

describe("timeline drag dates", () => {
  it("moves start and due together", () => {
    const start = noon(5);
    const due = noon(8);
    expect(draggedDates(drag("move", start, due, 3))).toEqual({
      start: shiftUnix(start, 3),
      due: shiftUnix(due, 3),
    });
  });

  it("keeps a missing start open while moving a milestone", () => {
    const due = noon(8);
    expect(draggedDates(drag("move", null, due, 2))).toEqual({
      start: null,
      due: shiftUnix(due, 2),
    });
  });

  it("never crosses the other end while resizing", () => {
    const start = noon(5);
    const due = noon(8);
    expect(draggedDates(drag("start", start, due, 30))).toEqual({
      start: due,
      due,
    });
    expect(draggedDates(drag("end", start, due, -30))).toEqual({
      start,
      due: start,
    });
  });

  it("snaps pixels symmetrically to whole days", () => {
    expect(pixelsToDays(49.9, 100, 10)).toBe(5);
    expect(pixelsToDays(-24.9, 100, 10)).toBe(-2);
    expect(pixelsToDays(-25, 100, 10)).toBe(-3);
  });
});
