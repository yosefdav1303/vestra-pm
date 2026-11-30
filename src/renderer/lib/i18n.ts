import { ID } from "./i18n-id";

export type Lang = "en" | "id";
export const LANG_KEY = "vestra.lang";

export function getLang(): Lang {
  try {
    return localStorage.getItem(LANG_KEY) === "id" ? "id" : "en";
  } catch {
    return "en";
  }
}

// Bahasa dibaca sekali saat modul dimuat; mengganti bahasa memuat ulang
// jendela supaya konstanta tingkat modul ikut diterjemahkan.
const lang = getLang();

/** Teks sumber berbahasa Inggris; `{0}`, `{1}` diganti argumen. */
export function t(en: string, ...args: unknown[]): string {
  const text = lang === "id" ? (ID[en] ?? en) : en;
  if (args.length === 0) return text;
  return text.replace(/\{(\d+)\}/g, (_, index) =>
    String(args[Number(index)] ?? ""),
  );
}

export function setLang(next: Lang): void {
  try {
    localStorage.setItem(LANG_KEY, next);
  } catch {
    return;
  }
  window.location.reload();
}

export const dateLocale = (): string => (lang === "id" ? "id-ID" : "en-GB");
