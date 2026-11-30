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
const COUNTED =
  /(^|[^\d.,])1 (open |done |more )?(days|tasks|points|results|items|sessions|projects|pages|notes|files)\b/g;

/**
 * Teks sumber berbahasa Inggris. Argumen string kedua yang bukan angka
 * dipakai sebagai konteks ("Type" kata kerja vs kata benda).
 */
export function t(en: string, ...args: unknown[]): string {
  const context = !en.includes("{0}") && typeof args[0] === "string";
  const key = context ? `${en}|${args[0]}` : en;
  const text = lang === "id" ? (ID[key] ?? ID[en] ?? en) : en;
  if (context || args.length === 0) return text;
  const filled = text.replace(/\{(\d+)\}/g, (_, index) =>
    String(args[Number(index)] ?? ""),
  );
  if (lang === "id") return filled;
  return filled.replace(
    COUNTED,
    (_, lead, mid, noun) => `${lead}1 ${mid ?? ""}${noun.slice(0, -1)}`,
  );
}

/** "1 task", "2 tasks"; bahasa Indonesia tidak mengenal bentuk jamak. */
export function plural(count: number, noun: string): string {
  return lang === "id" || count === 1 ? noun : `${noun}s`;
}

/** "1 day", "3 days", "3 hari". */
export function days(count: number): string {
  return `${count} ${lang === "id" ? "hari" : count === 1 ? "day" : "days"}`;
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
