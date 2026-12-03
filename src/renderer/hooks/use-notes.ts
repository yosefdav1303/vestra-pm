import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  archiveNote,
  convertNoteToTask,
  createNote,
  deleteNote,
  listNotes,
  listNoteVersions,
  listTrashedNotes,
  type NoteInput,
  purgeNote,
  restoreNote,
  restoreNoteVersion,
  setNoteMeta,
  setNoteProject,
  updateNote,
} from "@/renderer/lib/ipc/notes";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useNoteVersions(id: number | null) {
  return useQuery({
    queryKey: ["notes", id, "versions"] as const,
    queryFn: () => listNoteVersions(id ?? 0),
    enabled: Boolean(id),
  });
}

export function useRestoreNoteVersion() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, versionId }: { id: number; versionId: number }) =>
      restoreNoteVersion(id, versionId),
    onSuccess: (_note, variables) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      queryClient.invalidateQueries({
        queryKey: ["notes", variables.id, "versions"],
      });
    },
    onError: (error) => toast.error(error.message),
  });
}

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
      toast.success(t('Note "{0}" created', note.title));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useUpdateNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, input }: { id: number; input: NoteInput }) =>
      updateNote(id, input),
    // Tanpa toast: autosave berjalan terus saat mengetik, statusnya sudah
    // tampil sebagai "Saved hh:mm" di editor.
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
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
      toast.success(t("Note moved to Archive"));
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
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedNotes });
      toast.success(t("Note moved to Trash"));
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
      toast.success(t('Task "{0}" created from note', task.title));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useTrashedNotes() {
  return useQuery({
    queryKey: queryKeys.trashedNotes,
    queryFn: listTrashedNotes,
  });
}

export function useSetNoteMeta() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      parentId,
      favorite,
    }: {
      id: number;
      parentId: number | null;
      favorite: boolean;
    }) => setNoteMeta(id, parentId, favorite),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetNoteProject() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, projectId }: { id: number; projectId: number | null }) =>
      setNoteProject(id, projectId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useRestoreNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => restoreNote(id),
    onSuccess: (note) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedNotes });
      toast.success(t('Note "{0}" restored', note.title));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function usePurgeNote() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => purgeNote(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedNotes });
      toast.success(t("Note permanently deleted"));
    },
    onError: (error) => toast.error(error.message),
  });
}
