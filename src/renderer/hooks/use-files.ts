import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  importFile,
  listFileAssets,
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
    mutationFn: ({ file, folder }: { file: File; folder: string }) =>
      importFile(file, folder),
    onSuccess: (asset) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.files });
      toast.success(t("{0} copied to folder {1}", asset.name, asset.folder));
    },
    onError: (error) => toast.error(error.message),
  });
}
