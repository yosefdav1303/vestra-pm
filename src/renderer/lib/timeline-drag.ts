import type { Task } from "@/renderer/lib/ipc/schemas";
import type { UpdateTaskInput } from "@/renderer/lib/ipc/tasks";

export type DragMode = "move" | "start" | "end";
export type TimelineDrag = {
  id: number;
  mode: DragMode;
  pointerStart: number;
  laneWidth: number;
  start: number | null;
  due: number | null;
  delta: number;
};

export function pixelsToDays(
  pixels: number,
  width: number,
  days: number,
): number {
  const value = (pixels * days) / width;
  return Math.sign(value) * Math.round(Math.abs(value));
}

export function shiftUnix(unix: number, days: number): number {
  const date = new Date(unix * 1000);
  date.setDate(date.getDate() + days);
  return Math.floor(date.getTime() / 1000);
}

export function draggedDates(drag: TimelineDrag): {
  start: number | null;
  due: number | null;
} {
  if (drag.delta === 0) return { start: drag.start, due: drag.due };
  if (drag.mode === "move") {
    return {
      start: drag.start === null ? null : shiftUnix(drag.start, drag.delta),
      due: drag.due === null ? null : shiftUnix(drag.due, drag.delta),
    };
  }
  if (drag.start === null || drag.due === null) {
    return { start: drag.start, due: drag.due };
  }
  if (drag.mode === "start") {
    return {
      start: Math.min(shiftUnix(drag.start, drag.delta), drag.due),
      due: drag.due,
    };
  }
  return {
    start: drag.start,
    due: Math.max(shiftUnix(drag.due, drag.delta), drag.start),
  };
}

export function dateUpdate(
  task: Task,
  start: number | null,
  due: number | null,
): UpdateTaskInput {
  return {
    title: task.title,
    description: task.description,
    priority: task.priority,
    owner: task.owner,
    estimate: task.estimate,
    requirement: task.requirement,
    projectId: task.projectId,
    sprintId: task.sprintId,
    dueDate: due,
    startDate: start,
  };
}
