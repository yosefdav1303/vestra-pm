export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes)) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatAge(timestamp: number): string {
  if (!timestamp) return "baru saja";
  const date = new Date(timestamp * 1000);
  return `Diperbarui ${date.toLocaleDateString("id-ID", {
    day: "numeric",
    month: "short",
  })}`;
}

export function formatCount(value: number): string {
  return new Intl.NumberFormat("id-ID").format(value);
}

export function formatRelative(timestamp: number): string {
  if (!timestamp) return "baru saja";
  const seconds = Math.max(0, Math.floor(Date.now() / 1000) - timestamp);
  if (seconds < 60) return "baru saja";
  if (seconds < 3600) return `${Math.floor(seconds / 60)} menit lalu`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} jam lalu`;
  if (seconds < 604_800) return `${Math.floor(seconds / 86_400)} hari lalu`;
  return formatAge(timestamp).replace("Diperbarui ", "");
}

export function fileExtension(name: string): string {
  return name.split(".").pop()?.toLowerCase() ?? "file";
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
  return new Date().toLocaleDateString("id-ID", {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

export function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 11) return "Selamat pagi";
  if (hour < 15) return "Selamat siang";
  if (hour < 19) return "Selamat sore";
  return "Selamat malam";
}
