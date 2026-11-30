import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { t } from "@/renderer/lib/i18n";
import { isDesktop } from "./ipc/client";

/**
 * Notch dibuat dari Rust saat startup. Fungsi ini hanya menampilkan atau
 * menyembunyikannya, tanpa membuat jendela baru.
 */
export async function toggleNotchWindow(): Promise<"shown" | "hidden"> {
  if (!isDesktop()) {
    throw new Error(t("The Notch is only available in the desktop app."));
  }

  const window = await WebviewWindow.getByLabel("notch");
  if (!window) throw new Error(t("Notch window not found."));

  if (await window.isVisible()) {
    await window.hide();
    return "hidden";
  }

  await window.show();
  // Beberapa window manager melepas always-on-top saat jendela disembunyikan.
  await window.setAlwaysOnTop(true);
  return "shown";
}
