import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  archiveNote,
  convertNoteToTask,
  createNote,
  deleteNote,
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
