import { invoke } from "@tauri-apps/api/core";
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

  let window = await WebviewWindow.getByLabel("notch");
  if (!window) {
    // Windows bisa menghancurkan webview lewat taskbar walau notch singleton.
    await invoke("ensure_notch_window").catch(() => undefined);
    window = await WebviewWindow.getByLabel("notch");
  }
  if (!window) throw new Error(t("Notch window not found."));

  // WebView2/Windows kadang melaporkan status visible yang basi setelah
  // hide/show. Simpan aksi terakhir user sebagai sumber kebenaran toggle;
  // isVisible hanya dipakai untuk pertama kali sebelum ada state lokal.
  const stateKey = "vestra.notch.visible";
  const stored = localStorage.getItem(stateKey);
  const visible =
    stored === null
      ? await window.isVisible().catch(() => true)
      : stored === "true";

  if (visible) {
    await window.hide();
    localStorage.setItem(stateKey, "false");
    return "hidden";
  }

  // Di Windows jendela yang disembunyikan dapat tersisa minimized/offscreen.
  // Pulihkan dulu, aktifkan kembali always-on-top, lalu posisikan ulang ke
  // tengah atas sebelum akhirnya difokuskan ringan supaya benar-benar tampil.
  await window.unminimize().catch(() => undefined);
  await window.setAlwaysOnTop(true).catch(() => undefined);
  await window.show();
  // Windows kadang menampilkan notch lagi di taskbar setelah hide/show.
  await window.setSkipTaskbar(true).catch(() => undefined);
  // Beberapa window manager melepas always-on-top saat jendela disembunyikan.
  await window.setAlwaysOnTop(true).catch(() => undefined);
  // Window manager bisa menaruh ulang jendela di tengah layar; resize_notch
  // mengembalikannya ke tengah tepi atas.
  const [size, scale] = await Promise.all([
    window.innerSize(),
    window.scaleFactor(),
  ]);
  await invoke("resize_notch", {
    width: size.width / scale,
    height: size.height / scale,
  }).catch(() => undefined);
  await window.setFocus().catch(() => undefined);
  localStorage.setItem(stateKey, "true");
  return "shown";
}
