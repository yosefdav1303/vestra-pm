import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ErrorBoundary } from "./app/error-boundary";
import { Providers } from "./app/providers";
import { AppRouter } from "./app/router";
import { applyTheme } from "./lib/theme";
import "./styles/globals.css";

applyTheme();
// Di dalam Tauri jendela utama tidak punya bar judul OS (lihat tauri.conf).
if ("__TAURI_INTERNALS__" in window) {
  document.documentElement.classList.add("win-frameless");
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
