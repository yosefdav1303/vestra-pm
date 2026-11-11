import { callParsed } from "./client";
import {
  type Project,
  projectSchema,
  projectsSchema
} from "./schemas";

export function listProjects(): Promise<Project[]> {
  return callParsed("list_projects", (value) => projectsSchema.parse(value));
}

export function createProject(
  name: string,
  description: string
): Promise<Project> {
  return callParsed(
    "create_project",
    (value) => projectSchema.parse(value),
    { name, description }
  );
}
