import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  addFiles,
  addFolder,
  addPaths,
  createFileFolder,
  deleteFileAsset,
  type FileOwner,
  importFile,
  listFileAssets,
  listFileFolders,
  moveFileAsset,
  openFileAsset,
  previewFileAsset,
  registerFileAsset,
  revealFileAsset,
} from "@/renderer/lib/ipc/files";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useFileAssets() {
  return useQuery({
    queryKey: queryKeys.files,
    queryFn: listFileAssets,
  });
}

/** Preview hanya diambil saat drawer dibuka (`enabled`). */
export function useFilePreview(id: number | null) {
  return useQuery({
    queryKey: queryKeys.filePreview(id ?? -1),
    queryFn: () => previewFileAsset(id as number),
    enabled: id !== null,
  });
}

export function useOpenFileAsset() {
  return useMutation({
    mutationFn: (id: number) => openFileAsset(id),
    onError: (error) => toast.error(error.message),
  });
}

export function useRevealFileAsset() {
  return useMutation({
    mutationFn: (id: number) => revealFileAsset(id),
    onError: (error) => toast.error(error.message),
  });
}

export function useRegisterFileAsset() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      sourcePath,
      folder,
    }: {
      sourcePath: string;
      folder: string;
    }) => registerFileAsset(sourcePath, folder),
    onSuccess: (asset) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      toast.success(t("{0} registered", asset.name));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useImportFile() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      file,
      folder,
      owner,
    }: {
      file: File;
      folder: string;
      owner?: FileOwner;
    }) => importFile(file, folder, owner),
    onSuccess: (asset) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      toast.success(t("{0} copied to folder {1}", asset.name, asset.folder));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useFileFolders() {
  return useQuery({
    queryKey: queryKeys.fileFolders,
    queryFn: listFileFolders,
  });
}

/** Tambah file atau folder lewat dialog OS. Batal memilih = tidak ada pesan. */
export function useAddFiles() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      kind,
      folder,
      owner,
      paths,
    }: {
      kind: "files" | "folder";
      folder: string;
      owner?: FileOwner;
      /** Path dari drag-and-drop; bila ada, dialog tidak dibuka. */
      paths?: string[];
    }) =>
      paths
        ? addPaths(paths, folder, owner)
        : kind === "folder"
          ? addFolder(folder, owner)
          : addFiles(folder, owner),
    onSuccess: (added) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      if (added.length === 1) toast.success(t("{0} added", added[0].name));
      else if (added.length > 1)
        toast.success(t("{0} files added", added.length));
    },
    onError: (error) => {
      // Sebagian file bisa sudah tersalin sebelum gagal.
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      toast.error(error.message);
    },
  });
}

export function useCreateFileFolder() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (folder: string) => createFileFolder(folder),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.fileFolders }),
    onError: (error) => toast.error(error.message),
  });
}

export function useDeleteFileAsset() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => deleteFileAsset(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      toast.success(t("File deleted"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useMoveFileAsset() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      name,
      folder,
    }: {
      id: number;
      name: string;
      folder: string;
    }) => moveFileAsset(id, name, folder),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.files }),
    onError: (error) => toast.error(error.message),
  });
}
