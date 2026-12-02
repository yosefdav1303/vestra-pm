import { invoke } from "@tauri-apps/api/core";
import { t } from "@/renderer/lib/i18n";
import { isDesktop } from "./ipc/client";

/**
 * Notch dibuat dari Rust saat startup. Toggle dilakukan backend supaya state
 * tetap benar walau user menutup notch lewat taskbar/window manager atau app
 * baru saja restart.
 */
export async function toggleNotchWindow(): Promise<"shown" | "hidden"> {
  if (!isDesktop()) {
    throw new Error(t("The Notch is only available in the desktop app."));
  }
  return invoke<"shown" | "hidden">("toggle_notch_window");
}
