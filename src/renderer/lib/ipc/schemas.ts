import { z } from "zod";

/*
  Skema ini mendeskripsikan bentuk "wire" dari Rust (snake_case), lalu
  memetakannya ke bentuk yang dipakai React (camelCase). Kalau backend
  menambah atau mengganti field, parsing gagal keras alih-alih menghasilkan
  `undefined` yang diam-diam menyebar ke UI.
*/

const int = z.number().int();

export const taskStatusSchema = z.enum([
  "backlog",
  "todo",
  "in_progress",
  "review",
  "done",
  "cancelled",
]);
export type TaskStatus = z.infer<typeof taskStatusSchema>;

export const workspaceStatusSchema = z
  .object({
    root: z.string(),
    custom_root: z.boolean().default(false),
    database: z.string(),
    folders: z.array(z.string()),
    schema_version: int,
    has_provider: z.boolean(),
  })
  .transform(({ schema_version, has_provider, custom_root, ...rest }) => ({
    ...rest,
    customRoot: custom_root,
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
    parent_id: int.nullable(),
    favorite: z.boolean(),
    deleted_at: int.nullable(),
    project_id: int.nullable().default(null),
  })
  .transform(({ updated_at, parent_id, deleted_at, project_id, ...rest }) => ({
    ...rest,
    projectId: project_id,
    updatedAt: updated_at,
    parentId: parent_id,
    deletedAt: deleted_at,
  }));
export type Note = z.infer<typeof noteSchema>;

export const notesSchema = z.array(noteSchema);

export const canvasItemSchema = z
  .object({
    id: int,
    kind: z.enum([
      "sticky",
      "frame",
      "task",
      "connector",
      "stroke",
      "shape",
      "text",
      "component",
    ]),
    x: z.number(),
    y: z.number(),
    w: z.number(),
    h: z.number(),
    text: z.string(),
    color: z.string(),
    from_id: int.nullable(),
    to_id: int.nullable(),
    updated_at: int,
  })
  .transform(({ from_id, to_id, updated_at, ...rest }) => ({
    ...rest,
    fromId: from_id,
    toId: to_id,
    updatedAt: updated_at,
  }));
export type CanvasItem = z.infer<typeof canvasItemSchema>;

export const canvasItemsSchema = z.array(canvasItemSchema);

export const projectSchema = z
  .object({
    id: int,
    name: z.string(),
    description: z.string(),
    status: z.string(),
    color: z.string().default(""),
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
    starts_at: int.nullable(),
    ends_at: int.nullable(),
  })
  .transform(({ project_id, updated_at, starts_at, ends_at, ...rest }) => ({
    ...rest,
    projectId: project_id,
    updatedAt: updated_at,
    startsAt: starts_at,
    endsAt: ends_at,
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
    due_date: int.nullable(),
    owner: z.string(),
    estimate: z.string(),
    requirement: z.string(),
    completed_at: int.nullable(),
    start_date: int.nullable().default(null),
    parent_id: int.nullable().default(null),
    recurrence: z.string().default(""),
    depends_on: z.string().default(""),
    custom_fields: z.string().default("{}"),
    recurring_parent_id: int.nullable().default(null),
    recurrence_anchor: int.nullable().default(null),
    deleted_at: int.nullable().default(null),
  })
  .transform(
    ({
      project_id,
      sprint_id,
      needs_triage,
      updated_at,
      due_date,
      completed_at,
      start_date,
      parent_id,
      depends_on,
      custom_fields,
      recurring_parent_id,
      recurrence_anchor,
      deleted_at,
      ...rest
    }) => ({
      startDate: start_date,
      completedAt: completed_at,
      ...rest,
      projectId: project_id,
      sprintId: sprint_id,
      needsTriage: needs_triage,
      updatedAt: updated_at,
      dueDate: due_date,
      parentId: parent_id,
      dependsOn: depends_on
        .split(",")
        .map((value) => Number(value.trim()))
        .filter((value) => Number.isInteger(value) && value > 0),
      recurringParentId: recurring_parent_id,
      recurrenceAnchor: recurrence_anchor,
      deletedAt: deleted_at,
      customFields: (() => {
        try {
          const parsed = JSON.parse(custom_fields || "{}") as unknown;
          return parsed && typeof parsed === "object" && !Array.isArray(parsed)
            ? (parsed as Record<string, unknown>)
            : {};
        } catch {
          return {};
        }
      })(),
    }),
  );
export type Task = z.infer<typeof taskSchema>;

export const tasksSchema = z.array(taskSchema);

export const taskCommentSchema = z
  .object({
    id: int,
    task_id: int,
    body: z.string(),
    kind: z.enum(["comment", "activity"]).default("comment"),
    created_at: int,
  })
  .transform(({ task_id, created_at, ...rest }) => ({
    ...rest,
    taskId: task_id,
    createdAt: created_at,
  }));
export type TaskComment = z.infer<typeof taskCommentSchema>;
export const taskCommentsSchema = z.array(taskCommentSchema);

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
    location: z.string().default(""),
    external_path: z.string().default(""),
    project_id: int.nullable().default(null),
    sprint_id: int.nullable().default(null),
  })
  .transform(
    ({
      project_id,
      sprint_id,
      relative_path,
      mime_type,
      size_bytes,
      preview_status,
      index_status,
      updated_at,
      external_path,
      ...rest
    }) => ({
      ...rest,
      projectId: project_id,
      sprintId: sprint_id,
      externalPath: external_path,
      relativePath: relative_path,
      mimeType: mime_type,
      sizeBytes: size_bytes,
      previewStatus: preview_status,
      indexStatus: index_status,
      updatedAt: updated_at,
    }),
  );
export type FileAsset = z.infer<typeof fileAssetSchema>;

export const clipboardImageSchema = z
  .object({
    name: z.string(),
    mime_type: z.string(),
    bytes: z.array(z.number().int().min(0).max(255)),
  })
  .transform(({ mime_type, ...rest }) => ({
    ...rest,
    mimeType: mime_type,
  }));
export type ClipboardImage = z.infer<typeof clipboardImageSchema>;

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
    data_url: z.string().nullable().default(null),
  })
  .transform(({ relative_path, mime_type, data_url, ...rest }) => ({
    ...rest,
    dataUrl: data_url,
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
  })
  .transform(({ entity_type, ...rest }) => ({
    ...rest,
    entityType: entity_type,
  }));
export type SearchHit = z.infer<typeof searchHitSchema>;

export const searchHitsSchema = z.array(searchHitSchema);

export const focusSessionSchema = z
  .object({
    id: int,
    task_id: int.nullable(),
    started_at: int,
    seconds: int,
  })
  .transform(({ task_id, started_at, ...rest }) => ({
    ...rest,
    taskId: task_id,
    startedAt: started_at,
  }));
export type FocusSession = z.infer<typeof focusSessionSchema>;

export const focusSessionsSchema = z.array(focusSessionSchema);
