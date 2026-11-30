import { call, callParsed } from "./client";
import {
  type Note,
  noteSchema,
  notesSchema,
  type Task,
  taskSchema,
} from "./schemas";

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
