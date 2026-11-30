export type Theme = "dark" | "light";
export const THEME_KEY = "vestra.theme";
export const PALETTE_KEY = "vestra.palette";

type Tone = { neutral: string; ink: string; primary: string };
export type Palette = { id: string; name: string; dark: Tone; light: Tone };

/**
 * Palet warna diambil dari tema bawaan Troupe (github.com/gnoviawan/troupe,
 * MIT). "vestra" memakai warna asli di v2.css tanpa penimpaan.
 */
export const PALETTES: Palette[] = [
  {
    id: "vestra",
    name: "Vestra",
    dark: { neutral: "#0a0a0a", ink: "#fafafa", primary: "#e8e8e8" },
    light: { neutral: "#ffffff", ink: "#1a1a1a", primary: "#1f1f1f" },
  },
  {
    id: "troupe",
    name: "Troupe",
    dark: { neutral: "#08090a", ink: "#e8e8ea", primary: "#3b9eff" },
    light: { neutral: "#fcfcfd", ink: "#1c2024", primary: "#0d74ce" },
  },
  {
    id: "cursor",
    name: "Cursor",
    dark: { neutral: "#181818", ink: "#e4e4e4", primary: "#88c0d0" },
    light: { neutral: "#fcfcfc", ink: "#141414", primary: "#6f9ba6" },
  },
  {
    id: "catppuccin",
    name: "Catppuccin",
    dark: { neutral: "#1e1e2e", ink: "#cdd6f4", primary: "#b4befe" },
    light: { neutral: "#f5e0dc", ink: "#4c4f69", primary: "#7287fd" },
  },
  {
    id: "dracula",
    name: "Dracula",
    dark: { neutral: "#1d1e28", ink: "#f8f8f2", primary: "#bd93f9" },
    light: { neutral: "#f8f8f2", ink: "#1f1f2f", primary: "#7c6bf5" },
  },
  {
    id: "nord",
    name: "Nord",
    dark: { neutral: "#2e3440", ink: "#eceff4", primary: "#88c0d0" },
    light: { neutral: "#eceff4", ink: "#2e3440", primary: "#5e81ac" },
  },
  {
    id: "gruvbox",
    name: "Gruvbox",
    dark: { neutral: "#282828", ink: "#ebdbb2", primary: "#83a598" },
    light: { neutral: "#fbf1c7", ink: "#3c3836", primary: "#076678" },
  },
  {
    id: "tokyonight",
    name: "Tokyo Night",
    dark: { neutral: "#1a1b26", ink: "#c0caf5", primary: "#7aa2f7" },
    light: { neutral: "#e1e2e7", ink: "#273153", primary: "#2e7de9" },
  },
  {
    id: "ayu",
    name: "Ayu",
    dark: { neutral: "#0b0e14", ink: "#bfbdb6", primary: "#39bae6" },
    light: { neutral: "#fdfaf4", ink: "#4f5964", primary: "#4aa8c8" },
  },
  {
    id: "one-dark",
    name: "One Dark",
    dark: { neutral: "#282c34", ink: "#abb2bf", primary: "#61afef" },
    light: { neutral: "#fafafa", ink: "#383a42", primary: "#4078f2" },
  },
  {
    id: "github",
    name: "GitHub",
    dark: { neutral: "#0d1117", ink: "#c9d1d9", primary: "#58a6ff" },
    light: { neutral: "#ffffff", ink: "#24292f", primary: "#0969da" },
  },
];

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Tema tetap berlaku untuk sesi ini.
  }
}

export function getTheme(): Theme {
  return read(THEME_KEY) === "light" ? "light" : "dark";
}

export function getPalette(): string {
  const id = read(PALETTE_KEY);
  return PALETTES.some((palette) => palette.id === id)
    ? (id as string)
    : "vestra";
}

/** Variabel yang diturunkan dari tiga warna palet. */
export function paletteVars(tone: Tone, theme: Theme): Record<string, string> {
  const { neutral, ink, primary } = tone;
  const mix = (a: string, b: string, share: number) =>
    `color-mix(in oklab, ${a}, ${b} ${share}%)`;
  const dark = theme === "dark";
  const card = mix(neutral, ink, dark ? 6 : 3);
  const side = dark ? mix(neutral, "#000", 22) : mix(neutral, ink, 4);
  const sec = mix(neutral, ink, dark ? 12 : 8);
  const mut = mix(ink, neutral, dark ? 32 : 38);
  const pop = dark ? mix(neutral, ink, 5) : neutral;
  const onPrimary = dark ? neutral : "#fff";
  return {
    "--bg": neutral,
    "--fg": ink,
    "--fg2": mix(ink, neutral, 10),
    "--card": card,
    "--side": side,
    "--sec": sec,
    "--mut": mut,
    "--dim": mix(ink, neutral, dark ? 50 : 55),
    "--pop": pop,
    "--primary": primary,
    "--primary-fg": onPrimary,
    "--blue": primary,
    "--blue-bg": `color-mix(in oklab, ${primary} 15%, transparent)`,
    "--background": neutral,
    "--foreground": ink,
    "--card-foreground": ink,
    "--popover": pop,
    "--popover-foreground": ink,
    "--primary-foreground": onPrimary,
    "--secondary": sec,
    "--secondary-foreground": ink,
    "--muted": sec,
    "--muted-foreground": mut,
    "--accent": sec,
    "--accent-foreground": ink,
    "--sidebar": side,
    "--sidebar-foreground": ink,
  };
}

const APPLIED = Object.keys(
  paletteVars({ neutral: "", ink: "", primary: "" }, "dark"),
);

/** Hanya dipanggil dari jendela utama; Notch selalu gelap. */
export function applyTheme(
  theme: Theme = getTheme(),
  paletteId: string = getPalette(),
): void {
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.palette = paletteId;
  for (const name of APPLIED) root.style.removeProperty(name);
  const palette = PALETTES.find((item) => item.id === paletteId);
  if (!palette || palette.id === "vestra") return;
  for (const [name, value] of Object.entries(
    paletteVars(palette[theme], theme),
  )) {
    root.style.setProperty(name, value);
  }
}

export function setTheme(theme: Theme): void {
  write(THEME_KEY, theme);
  applyTheme(theme);
}

export function setPalette(id: string): void {
  write(PALETTE_KEY, id);
  applyTheme(getTheme(), id);
}
