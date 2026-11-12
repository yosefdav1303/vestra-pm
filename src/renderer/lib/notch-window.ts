import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { isDesktop } from "./ipc/client";

/**
 * Notch dibuat dari Rust saat startup. Fungsi ini hanya menampilkan atau
 * menyembunyikannya, tanpa membuat jendela baru.
 */
export async function toggleNotchWindow(): Promise<"shown" | "hidden"> {
  if (!isDesktop()) {
    throw new Error("Notch hanya tersedia di aplikasi desktop.");
  }

  const window = await WebviewWindow.getByLabel("notch");
  if (!window) throw new Error("Jendela notch tidak ditemukan.");

  if (await window.isVisible()) {
    await window.hide();
    return "hidden";
  }

  await window.show();
  return "shown";
}
