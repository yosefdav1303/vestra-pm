import { dateLocale, getLang, t } from "@/renderer/lib/i18n";

export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes)) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function shortDate(timestamp: number): string {
  return new Date(timestamp * 1000).toLocaleDateString(dateLocale(), {
    day: "numeric",
    month: "short",
  });
}

export function formatAge(timestamp: number): string {
  if (!timestamp) return t("just now");
  return t("Updated {0}", shortDate(timestamp));
}

export function formatCount(value: number): string {
  return new Intl.NumberFormat(dateLocale()).format(value);
}

export function formatRelative(timestamp: number): string {
  if (!timestamp) return t("just now");
  const seconds = Math.max(0, Math.floor(Date.now() / 1000) - timestamp);
  if (seconds < 60) return t("just now");
  if (seconds < 3600) return t("{0} min ago", Math.floor(seconds / 60));
  if (seconds < 86_400) return t("{0} h ago", Math.floor(seconds / 3600));
  if (seconds < 604_800) return t("{0} d ago", Math.floor(seconds / 86_400));
  return shortDate(timestamp);
}

export function fileExtension(name: string): string {
  const base = name.split(/[\\/]/).pop() ?? name;
  const dot = base.lastIndexOf(".");
  return dot > 0 && dot < base.length - 1
    ? base.slice(dot + 1).toLowerCase()
    : "file";
}

export type FileKind = "text" | "sheet" | "image" | "pdf" | "other";

export function fileKind(name: string, mimeType = ""): FileKind {
  const ext = fileExtension(name);
  if (["md", "markdown", "txt", "log", "json"].includes(ext)) return "text";
  if (["csv", "xls", "xlsx"].includes(ext)) return "sheet";
  if (["jpg", "jpeg", "png", "gif", "webp", "svg"].includes(ext))
    return "image";
  if (ext === "pdf" || mimeType.includes("pdf")) return "pdf";
  return "other";
}

export function todayLabel(): string {
  return new Date().toLocaleDateString(dateLocale(), {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

export function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 11) return t("Good morning");
  if (hour < 15) return t("Good afternoon");
  if (hour < 19) return getLang() === "id" ? "Selamat sore" : "Good afternoon";
  return t("Good evening");
}
