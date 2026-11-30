import { t } from "@/renderer/lib/i18n";

export type WeatherIcon =
  | "clear"
  | "night"
  | "partly"
  | "cloud"
  | "fog"
  | "drizzle"
  | "rain"
  | "snow"
  | "storm";

/** Label dan ikon untuk kode cuaca WMO yang dipakai Open-Meteo. */
export function weatherLook(
  code: number,
  isDay: boolean,
): { label: string; icon: WeatherIcon } {
  if (code === 0) return { label: t("Clear"), icon: isDay ? "clear" : "night" };
  if (code === 1)
    return { label: t("Mostly clear"), icon: isDay ? "clear" : "night" };
  if (code === 2) return { label: t("Partly cloudy"), icon: "partly" };
  if (code === 3) return { label: t("Cloudy"), icon: "cloud" };
  if (code === 45 || code === 48) return { label: t("Fog"), icon: "fog" };
  if (code >= 51 && code <= 57) return { label: t("Drizzle"), icon: "drizzle" };
  if (code >= 61 && code <= 67) return { label: t("Rain"), icon: "rain" };
  if (code >= 71 && code <= 77) return { label: t("Snow"), icon: "snow" };
  if (code >= 80 && code <= 82) return { label: t("Showers"), icon: "rain" };
  if (code === 85 || code === 86) return { label: t("Snow"), icon: "snow" };
  if (code >= 95) return { label: t("Thunderstorm"), icon: "storm" };
  return { label: t("Cloudy"), icon: "cloud" };
}

/** "40" → 40, dibatasi 0–100; dipakai animasi volume/kecerahan Notch. */
export function levelPercent(value: number): number {
  return Math.min(100, Math.max(0, Math.round(value)));
}
