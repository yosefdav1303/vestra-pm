import { callParsed } from "./client";
import { type Sprint, sprintSchema, sprintsSchema } from "./schemas";

export function listSprints(): Promise<Sprint[]> {
  return callParsed("list_sprints", (value) => sprintsSchema.parse(value));
}

export function createSprint(
  name: string,
  goal: string,
  projectId: number | null,
): Promise<Sprint> {
  return callParsed("create_sprint", (value) => sprintSchema.parse(value), {
    name,
    goal,
    projectId,
  });
}

export function setSprintDates(
  sprintId: number,
  startsAt: number | null,
  endsAt: number | null,
): Promise<Sprint> {
  return callParsed("set_sprint_dates", (value) => sprintSchema.parse(value), {
    sprintId,
    startsAt,
    endsAt,
  });
}
