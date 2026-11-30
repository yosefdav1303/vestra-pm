import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { t } from "@/renderer/lib/i18n";

const inTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Tombol jendela milik app; bar judul bawaan OS dimatikan supaya ikut tema. */
export function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!inTauri()) return;
    const appWindow = getCurrentWindow();
    let alive = true;
    const sync = () =>
      appWindow
        .isMaximized()
        .then((value) => {
          if (!alive) return;
          setMaximized(value);
          // Sudut membulat hanya saat jendela tidak memenuhi layar.
          document.documentElement.classList.toggle("win-max", value);
        })
        .catch(() => undefined);
    void sync();
    const off = appWindow.onResized(sync);
    return () => {
      alive = false;
      void off.then((stop) => stop()).catch(() => undefined);
    };
  }, []);

  if (!inTauri()) return null;
  const appWindow = getCurrentWindow();

  return (
    <div className="win-ctl">
      <button
        type="button"
        aria-label={t("Minimize")}
        onClick={() => void appWindow.minimize()}
      >
        <Minus />
      </button>
      <button
        type="button"
        aria-label={maximized ? t("Restore") : t("Maximize")}
        onClick={() => void appWindow.toggleMaximize()}
      >
        {maximized ? <Copy /> : <Square />}
      </button>
      <button
        type="button"
        className="win-close"
        aria-label={t("Close")}
        onClick={() => void appWindow.close()}
      >
        <X />
      </button>
    </div>
  );
}
