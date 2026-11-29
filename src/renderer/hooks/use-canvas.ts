import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  type CanvasItemInput,
  type CanvasItemUpdate,
  createCanvasItem,
  deleteCanvasItem,
  listCanvasItems,
  updateCanvasItem,
} from "@/renderer/lib/ipc/canvas";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useCanvasItems() {
  return useQuery({
    queryKey: queryKeys.canvas,
    queryFn: listCanvasItems,
  });
}

export function useCreateCanvasItem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CanvasItemInput) => createCanvasItem(input),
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
