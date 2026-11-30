import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  getProviderSettings,
  type ProviderSettingsInput,
  saveProviderSettings,
} from "@/renderer/lib/ipc/settings";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useProviderSettings() {
  return useQuery({
    queryKey: queryKeys.provider,
    queryFn: getProviderSettings,
  });
}

export function useSaveProviderSettings() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: ProviderSettingsInput) => saveProviderSettings(input),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.provider });
      queryClient.invalidateQueries({ queryKey: queryKeys.workspace });
      toast.success(t("Provider saved"));
    },
    onError: (error) => toast.error(error.message),
  });
}
