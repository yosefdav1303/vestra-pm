import { call, callParsed } from "./client";
import {
  type Note,
  type NoteBacklinks,
  noteBacklinksSchema,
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
};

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

export function listNoteBacklinks(noteId: number): Promise<NoteBacklinks> {
  return callParsed(
    "list_note_backlinks",
    (value) => noteBacklinksSchema.parse(value),
    { noteId },
  );
}

export function linkNoteTask(noteId: number, taskId: number): Promise<void> {
  return call<void>("link_note_task", { noteId, taskId });
}

export function getOrCreateDailyNote(
  dateKey: string,
  title: string,
): Promise<Note> {
  return callParsed(
    "get_or_create_daily_note",
    (value) => noteSchema.parse(value),
    {
      dateKey,
      title,
    },
  );
}
