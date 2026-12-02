import { z } from "zod";
import { call, callParsed } from "./client";
import {
  type Note,
  noteSchema,
  notesSchema,
  type Task,
  taskSchema,
} from "./schemas";

const noteVersionSchema = z
  .object({
    id: z.number().int(),
    note_id: z.number().int(),
    title: z.string(),
    created_at: z.number().int(),
    size_bytes: z.number().int(),
    preview: z.string(),
  })
  .transform(({ note_id, created_at, size_bytes, ...rest }) => ({
    ...rest,
    noteId: note_id,
    createdAt: created_at,
    sizeBytes: size_bytes,
  }));

export type NoteVersion = z.infer<typeof noteVersionSchema>;

export type NoteInput = {
  title: string;
  folder: string;
  tags: string;
  body: string;
  parentId?: number | null;
  projectId?: number | null;
};

export function listTrashedNotes(): Promise<Note[]> {
  return callParsed("list_trashed_notes", (value) => notesSchema.parse(value));
}

export function setNoteMeta(
  id: number,
  parentId: number | null,
  favorite: boolean,
): Promise<Note> {
  return callParsed("set_note_meta", (value) => noteSchema.parse(value), {
    noteId: id,
    parentId,
    favorite,
  });
}

export function setNoteProject(
  id: number,
  projectId: number | null,
): Promise<Note> {
  return callParsed("set_note_project", (value) => noteSchema.parse(value), {
    noteId: id,
    projectId,
  });
}

export function restoreNote(id: number): Promise<Note> {
  return callParsed("restore_note", (value) => noteSchema.parse(value), {
    noteId: id,
  });
}

export function purgeNote(id: number): Promise<void> {
  return call<void>("purge_note", { noteId: id });
}

export function listNotes(): Promise<Note[]> {
  return callParsed("list_notes", (value) => notesSchema.parse(value));
}

export function createNote(input: NoteInput): Promise<Note> {
  return callParsed("create_note", (value) => noteSchema.parse(value), input);
}

export function updateNote(id: number, input: NoteInput): Promise<Note> {
  return callParsed("update_note", (value) => noteSchema.parse(value), {
    noteId: id,
    ...input,
  });
}

export function archiveNote(id: number): Promise<Note> {
  return callParsed("archive_note", (value) => noteSchema.parse(value), {
    noteId: id,
  });
}

export function deleteNote(id: number): Promise<void> {
  return call<void>("delete_note", { noteId: id });
}

export function convertNoteToTask(id: number): Promise<Task> {
  return callParsed(
    "convert_note_to_task",
    (value) => taskSchema.parse(value),
    { noteId: id },
  );
}

export function listNoteVersions(noteId: number): Promise<NoteVersion[]> {
  return callParsed(
    "list_note_versions",
    (value) => z.array(noteVersionSchema).parse(value),
    { noteId },
  );
}

export function restoreNoteVersion(
  noteId: number,
  versionId: number,
): Promise<Note> {
  return callParsed(
    "restore_note_version",
    (value) => noteSchema.parse(value),
    {
      noteId,
      versionId,
    },
  );
}
