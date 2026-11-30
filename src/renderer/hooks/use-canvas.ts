import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  type CanvasItemInput,
  type CanvasItemUpdate,
  createCanvas,
  createCanvasItem,
  deleteCanvas,
  deleteCanvasItem,
  listCanvases,
  listCanvasItems,
  renameCanvas,
  updateCanvasItem,
} from "@/renderer/lib/ipc/canvas";
import { queryKeys } from "@/renderer/lib/query/keys";

const canvasesKey = [...queryKeys.canvas, "list"] as const;

export function useCanvases() {
  return useQuery({ queryKey: canvasesKey, queryFn: listCanvases });
}

export function useCreateCanvas() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => createCanvas(name),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: canvasesKey }),
    onError: (error) => toast.error(error.message),
  });
}

export function useRenameCanvas() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, name }: { id: number; name: string }) =>
      renameCanvas(id, name),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: canvasesKey }),
    onError: (error) => toast.error(error.message),
  });
}

export function useDeleteCanvas() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => deleteCanvas(id),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.canvas }),
    onError: (error) => toast.error(error.message),
  });
}

export function useCanvasItems(canvasId = 1) {
  return useQuery({
    queryKey: [...queryKeys.canvas, "items", canvasId],
    queryFn: () => listCanvasItems(canvasId),
  });
}

export function useCreateCanvasItem(canvasId = 1) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CanvasItemInput) =>
      createCanvasItem({ ...input, canvasId }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.canvas });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useUpdateCanvasItem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: number; input: CanvasItemUpdate }) =>
      updateCanvasItem(id, input),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.canvas });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useDeleteCanvasItem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => deleteCanvasItem(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.canvas });
    },
    onError: (error) => toast.error(error.message),
  });
}
