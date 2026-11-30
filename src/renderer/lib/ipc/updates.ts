import { z } from "zod";
import { call, callParsed } from "./client";

const updateInfoSchema = z.object({
  current: z.string(),
  latest: z.string(),
  available: z.boolean(),
  installable: z.boolean(),
  notes: z.string(),
  page: z.string(),
  size: z.number(),
});
export type UpdateInfo = z.infer<typeof updateInfoSchema>;

export const AUTO_UPDATE_KEY = "vestra.update.auto";
const LAST_CHECK_KEY = "vestra.update.checked";
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

export function checkUpdate(): Promise<UpdateInfo> {
  return callParsed("check_update", (value) => updateInfoSchema.parse(value));
}

/** Mengunduh dan memverifikasi installer; mengembalikan versinya. */
export function downloadUpdate(): Promise<string> {
  return call<string>("download_update");
}

/** Menjalankan installer yang sudah diunduh dan menutup aplikasi. */
export function launchUpdate(): Promise<void> {
  return call<void>("launch_update");
}

export function autoUpdateEnabled(): boolean {
  return localStorage.getItem(AUTO_UPDATE_KEY) !== "off";
}

export function setAutoUpdate(on: boolean): void {
  localStorage.setItem(AUTO_UPDATE_KEY, on ? "on" : "off");
}

/** Cek otomatis paling sering tiap 6 jam, supaya tidak kena batas API GitHub. */
export async function checkUpdateIfDue(
  now = Date.now(),
): Promise<UpdateInfo | null> {
  if (!autoUpdateEnabled()) return null;
  const last = Number(localStorage.getItem(LAST_CHECK_KEY));
  if (Number.isFinite(last) && last > 0 && now - last < CHECK_EVERY_MS) {
    return null;
  }
  const info = await checkUpdate();
  localStorage.setItem(LAST_CHECK_KEY, String(now));
  return info;
}
