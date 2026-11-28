import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  archiveNote,
  convertNoteToTask,
  createNote,
  deleteNote,
  getOrCreateDailyNote,
  linkNoteTask,
  listNoteBacklinks,
  listNotes,
  type NoteInput,
  updateNote,
} from "@/renderer/lib/ipc/notes";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useNotes() {
  return useQuery({
    queryKey: queryKeys.notes,
    queryFn: listNotes,
  });
}

export function useCreateNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: NoteInput) => createNote(input),
    onSuccess: (note) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      toast.success(`Note "${note.title}" dibuat`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useUpdateNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, input }: { id: number; input: NoteInput }) =>
      updateNote(id, input),
    onSuccess: (note) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      toast.success(`Note "${note.title}" diperbarui`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useArchiveNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => archiveNote(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      toast.success("Note dipindah ke Archive");
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useDeleteNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => deleteNote(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      toast.success("Note dihapus");
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useConvertNoteToTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => convertNoteToTask(id),
    onSuccess: (task) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      toast.success(`Task "${task.title}" dibuat dari note`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useNoteBacklinks(noteId: number) {
  return useQuery({
    queryKey: queryKeys.noteBacklinks(noteId),
    queryFn: () => listNoteBacklinks(noteId),
    enabled: noteId > 0,
  });
}

export function useLinkNoteTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ noteId, taskId }: { noteId: number; taskId: number }) =>
      linkNoteTask(noteId, taskId),
    onSuccess: (_, variables) => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.noteBacklinks(variables.noteId),
      });
      toast.success("Task dihubungkan ke note");
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useDailyNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ dateKey, title }: { dateKey: string; title: string }) =>
      getOrCreateDailyNote(dateKey, title),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
    },
    onError: (error) => toast.error(error.message),
  });
}
