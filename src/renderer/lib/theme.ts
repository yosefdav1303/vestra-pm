export type Theme = "dark" | "light";
export const THEME_KEY = "vestra.theme";

export function getTheme(): Theme {
  try {
    return localStorage.getItem(THEME_KEY) === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

/** Hanya dipanggil dari jendela utama; Notch selalu gelap. */
export function applyTheme(theme: Theme = getTheme()): void {
  document.documentElement.dataset.theme = theme;
}

export function setTheme(theme: Theme): void {
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Tema tetap berlaku untuk sesi ini.
  }
  applyTheme(theme);
}
