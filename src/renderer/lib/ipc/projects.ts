import { callParsed } from "./client";
import { type Project, projectSchema, projectsSchema } from "./schemas";

export function listProjects(): Promise<Project[]> {
  return callParsed("list_projects", (value) => projectsSchema.parse(value));
}

export function createProject(
  name: string,
  description: string,
): Promise<Project> {
  return callParsed("create_project", (value) => projectSchema.parse(value), {
    name,
    description,
  });
}

export function updateProject(
  id: number,
  input: { name: string; description: string },
): Promise<Project> {
  return callParsed("update_project", (v) => projectSchema.parse(v), {
    projectId: id,
    ...input,
  });
}
export function restoreProject(id: number): Promise<Project> {
  return callParsed("restore_project", (v) => projectSchema.parse(v), {
    projectId: id,
  });
}
export function archiveProject(id: number): Promise<Project> {
  return callParsed("archive_project", (v) => projectSchema.parse(v), {
    projectId: id,
  });
}
