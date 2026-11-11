import { callParsed } from "./client";
import {
  type ProviderSettings,
  providerSettingsSchema
} from "./schemas";

export type ProviderSettingsInput = {
  kind: ProviderSettings["kind"];
  name: string;
  model: string;
  url: string;
};

/** `null` berarti belum ada provider yang dikonfigurasi. */
export function getProviderSettings(): Promise<ProviderSettings | null> {
  return callParsed("get_provider_settings", (value) =>
    providerSettingsSchema.nullable().parse(value)
  );
}

export function saveProviderSettings(
  input: ProviderSettingsInput
): Promise<ProviderSettings> {
  return callParsed(
    "save_provider_settings",
    (value) => providerSettingsSchema.parse(value),
    input
  );
}
