import { callParsed } from "./client";
import {
  type FocusSession,
  focusSessionSchema,
  focusSessionsSchema,
} from "./schemas";

export function listFocusSessions(): Promise<FocusSession[]> {
  return callParsed("list_focus_sessions", (value) =>
    focusSessionsSchema.parse(value),
  );
}

export function addFocusSession(
  taskId: number | null,
  startedAt: number,
  seconds: number,
): Promise<FocusSession> {
  return callParsed(
    "add_focus_session",
    (value) => focusSessionSchema.parse(value),
    { taskId, startedAt, seconds },
  );
}
