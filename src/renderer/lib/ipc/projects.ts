import { call, callParsed } from "./client";
import { type Project, projectSchema, projectsSchema } from "./schemas";

export function listProjects(): Promise<Project[]> {
  return callParsed("list_projects", (value) => projectsSchema.parse(value));
}

export function createProject(
  name: string,
  description: string,
  color?: string,
): Promise<Project> {
  return callParsed("create_project", (value) => projectSchema.parse(value), {
    name,
    description,
    color: color ?? null,
  });
}

export function updateProject(
  id: number,
  input: { name: string; description: string; color?: string },
): Promise<Project> {
  return callParsed("update_project", (v) => projectSchema.parse(v), {
    projectId: id,
    ...input,
    color: input.color ?? null,
  });
}
export function setProjectStatus(id: number, status: string): Promise<void> {
  return call<void>("set_project_status", { projectId: id, status });
}
export function archiveProject(id: number): Promise<Project> {
  return callParsed("archive_project", (v) => projectSchema.parse(v), {
    projectId: id,
  });
}
