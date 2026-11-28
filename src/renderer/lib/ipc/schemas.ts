import { z } from "zod";

/*
  Skema ini mendeskripsikan bentuk "wire" dari Rust (snake_case), lalu
  memetakannya ke bentuk yang dipakai React (camelCase). Kalau backend
  menambah atau mengganti field, parsing gagal keras alih-alih menghasilkan
  `undefined` yang diam-diam menyebar ke UI.
*/

const int = z.number().int();

export const taskStatusSchema = z.enum([
  "todo",
  "in_progress",
  "blocked",
  "done",
  "cancelled",
]);
export type TaskStatus = z.infer<typeof taskStatusSchema>;

export const workspaceStatusSchema = z
  .object({
    root: z.string(),
    database: z.string(),
    folders: z.array(z.string()),
    schema_version: int,
    has_provider: z.boolean(),
  })
  .transform(({ schema_version, has_provider, ...rest }) => ({
    ...rest,
    schemaVersion: schema_version,
    hasProvider: has_provider,
  }));
export type WorkspaceStatus = z.infer<typeof workspaceStatusSchema>;

export const noteSchema = z
  .object({
    id: int,
    title: z.string(),
    folder: z.string(),
    tags: z.string(),
    body: z.string(),
    updated_at: int,
  })
  .transform(({ updated_at, ...rest }) => ({ ...rest, updatedAt: updated_at }));
export type Note = z.infer<typeof noteSchema>;

export const notesSchema = z.array(noteSchema);

export const projectSchema = z
  .object({
    id: int,
    name: z.string(),
    description: z.string(),
    status: z.string(),
    updated_at: int,
  })
  .transform(({ updated_at, ...rest }) => ({ ...rest, updatedAt: updated_at }));
export type Project = z.infer<typeof projectSchema>;

export const projectsSchema = z.array(projectSchema);

export const sprintSchema = z
  .object({
    id: int,
    project_id: int.nullable(),
    name: z.string(),
    goal: z.string(),
    status: z.string(),
    updated_at: int,
  })
  .transform(({ project_id, updated_at, ...rest }) => ({
    ...rest,
    projectId: project_id,
    updatedAt: updated_at,
  }));
export type Sprint = z.infer<typeof sprintSchema>;

export const sprintsSchema = z.array(sprintSchema);

export const taskSchema = z
  .object({
    id: int,
    title: z.string(),
    description: z.string(),
    status: taskStatusSchema,
    priority: z.string(),
    project_id: int.nullable(),
    sprint_id: int.nullable(),
    needs_triage: z.boolean(),
    updated_at: int,
    due_at: int.nullable(),
    recurrence: z.enum(["none", "daily", "weekly"]),
  })
  .transform(
    ({ project_id, sprint_id, needs_triage, updated_at, due_at, ...rest }) => ({
      ...rest,
      projectId: project_id,
      sprintId: sprint_id,
      needsTriage: needs_triage,
      updatedAt: updated_at,
      dueAt: due_at,
    }),
  );
export type Task = z.infer<typeof taskSchema>;

export const tasksSchema = z.array(taskSchema);

export const noteBacklinksSchema = z.object({
  notes: notesSchema,
  tasks: tasksSchema,
});
export type NoteBacklinks = z.infer<typeof noteBacklinksSchema>;

export const fileAssetSchema = z
  .object({
    id: int,
    name: z.string(),
    relative_path: z.string(),
    mime_type: z.string(),
    size_bytes: int,
    folder: z.string(),
    preview_status: z.string(),
    index_status: z.string(),
    availability: z.string(),
    updated_at: int,
  })
  .transform(
    ({
      relative_path,
      mime_type,
      size_bytes,
      preview_status,
      index_status,
      updated_at,
      ...rest
    }) => ({
      ...rest,
      relativePath: relative_path,
      mimeType: mime_type,
      sizeBytes: size_bytes,
      previewStatus: preview_status,
      indexStatus: index_status,
      updatedAt: updated_at,
    }),
  );
export type FileAsset = z.infer<typeof fileAssetSchema>;

export const filesSchema = z.array(fileAssetSchema);

export const filePreviewSchema = z
  .object({
    id: int,
    name: z.string(),
    relative_path: z.string(),
    mime_type: z.string(),
    text: z.string().nullable(),
    truncated: z.boolean(),
    message: z.string(),
  })
  .transform(({ relative_path, mime_type, ...rest }) => ({
    ...rest,
    relativePath: relative_path,
    mimeType: mime_type,
  }));
export type FilePreview = z.infer<typeof filePreviewSchema>;

export const providerSettingsSchema = z.object({
  kind: z.enum(["openai", "anthropic", "google", "ollama"]),
  name: z.string(),
  model: z.string(),
  url: z.string(),
});
export type ProviderSettings = z.infer<typeof providerSettingsSchema>;

export const searchHitSchema = z
  .object({
    entity_type: z.enum(["note", "task", "file", "project"]),
    id: int,
    title: z.string(),
    snippet: z.string(),
    needs_triage: z.boolean(),
  })
  .transform(({ entity_type, needs_triage, ...rest }) => ({
    ...rest,
    entityType: entity_type,
    needsTriage: needs_triage,
  }));
export type SearchHit = z.infer<typeof searchHitSchema>;

export const searchHitsSchema = z.array(searchHitSchema);
