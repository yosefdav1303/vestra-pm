import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ErrorBoundary } from "./app/error-boundary";
import { Providers } from "./app/providers";
import { AppRouter } from "./app/router";
import { recoverLegacyCaptureData } from "./lib/capture-recovery";
import { isFileDrag } from "./lib/ipc/files";
import { applyTheme } from "./lib/theme";
import "./styles/globals.css";

applyTheme();
void recoverLegacyCaptureData();
// Di dalam Tauri jendela utama tidak punya bar judul OS (lihat tauri.conf).
if ("__TAURI_INTERNALS__" in window) {
  document.documentElement.classList.add("win-frameless");
}

// File yang dijatuhkan di luar area drop tidak boleh membuat WebView pindah
// ke file itu dan menggantikan aplikasi.
for (const type of ["dragover", "drop"]) {
  window.addEventListener(type, (event) => {
    if (isFileDrag((event as DragEvent).dataTransfer)) event.preventDefault();
  });
}

const container = document.getElementById("root");
if (!container) throw new Error("Elemen #root tidak ditemukan di index.html");

createRoot(container).render(
  <StrictMode>
    <ErrorBoundary>
      <Providers>
        <AppRouter />
      </Providers>
    </ErrorBoundary>
  </StrictMode>,
);
