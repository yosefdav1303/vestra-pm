import { z } from "zod";

export const UI_ELEMENT_KINDS = [
  "frame",
  "browser",
  "phone",
  "sidebar",
  "nav",
  "header",
  "hero",
  "heading",
  "text",
  "button",
  "input",
  "card",
  "image",
  "chart",
  "table",
  "avatar",
  "badge",
  "metric",
  "list",
  "progress",
  "tabs",
  "divider",
] as const;
export type UiElementKind = (typeof UI_ELEMENT_KINDS)[number];

export type UiElement = {
  kind: UiElementKind;
  x: number;
  y: number;
  w: number;
  h: number;
  label: string;
  detail?: string;
  items?: string[];
  variant?: string;
  color: string;
};
export type UiDesign = {
  title: string;
  viewport: "desktop" | "mobile" | "tablet";
  elements: UiElement[];
};

const text = z.union([z.string(), z.number()]).transform(String);
const coordinate = z
  .union([
    z.number().finite(),
    z
      .string()
      .regex(/^-?\d+(?:\.\d+)?$/)
      .transform(Number),
  ])
  .nullish();
const schema = z.object({
  title: text.optional(),
  viewport: z.string().optional(),
  elements: z
    .array(
      z.object({
        kind: z.string().optional(),
        type: z.string().optional(),
        x: coordinate,
        y: coordinate,
        w: coordinate,
        h: coordinate,
        label: text.optional(),
        text: text.optional(),
        detail: text.optional(),
        items: z.array(text).max(8).optional(),
        variant: z.string().optional(),
        color: z.string().optional(),
      }),
    )
    .min(1),
});

function kindOf(value: string | undefined): UiElementKind {
  const normalized = (value ?? "").toLowerCase().replace(/[\s_-]+/g, "");
  const aliases: Record<string, UiElementKind> = {
    artboard: "browser",
    container: "frame",
    topbar: "nav",
    navbar: "nav",
    title: "heading",
    paragraph: "text",
    formfield: "input",
    field: "input",
    picture: "image",
    media: "image",
    graph: "chart",
    datatable: "table",
    user: "avatar",
    tag: "badge",
    stat: "metric",
    progressbar: "progress",
    tabbar: "tabs",
  };
  if (UI_ELEMENT_KINDS.includes(normalized as UiElementKind))
    return normalized as UiElementKind;
  return aliases[normalized] ?? "card";
}

function dimension(value: number | null | undefined, fallback: number): number {
  return typeof value === "number" && value >= 8 && value <= 1600
    ? Math.round(value)
    : fallback;
}

/** Membaca JSON wireframe UI/UX dari jawaban model. */
export function parseUiDesign(
  answer: string,
  fallback: string,
): UiDesign | null {
  const start = answer.indexOf("{");
  const end = answer.lastIndexOf("}");
  if (start < 0 || end <= start) return null;
  let raw: unknown;
  try {
    raw = JSON.parse(answer.slice(start, end + 1));
  } catch {
    return null;
  }
  const parsed = schema.safeParse(raw);
  if (!parsed.success) return null;
  const viewportRaw = (parsed.data.viewport ?? "").toLowerCase();
  const elements: UiElement[] = parsed.data.elements
    .slice(0, 80)
    .map((item) => ({
      kind: kindOf(item.kind ?? item.type),
      x: dimension(item.x, 0),
      y: dimension(item.y, 0),
      w: dimension(item.w, 120),
      h: dimension(item.h, 48),
      label: (item.label ?? item.text ?? "").trim().slice(0, 180),
      detail: item.detail?.trim().slice(0, 260) || undefined,
      items: item.items
        ?.map((entry) => entry.trim().slice(0, 90))
        .filter(Boolean)
        .slice(0, 8),
      variant: item.variant?.trim().slice(0, 40) || undefined,
      color: item.color?.trim() || "zinc",
    }))
    .filter((item) => item.kind === "frame" || item.label);
  if (!elements.length) return null;
  const viewport = viewportRaw.includes("mobile")
    ? ("mobile" as const)
    : viewportRaw.includes("tablet")
      ? ("tablet" as const)
      : ("desktop" as const);
  const title = (parsed.data.title ?? fallback).trim().slice(0, 90) || fallback;
  const hasShell = elements.some((item) =>
    ["frame", "browser", "phone"].includes(item.kind),
  );
  if (!hasShell) {
    const minX = Math.min(...elements.map((item) => item.x));
    const minY = Math.min(...elements.map((item) => item.y));
    const maxX = Math.max(...elements.map((item) => item.x + item.w));
    const maxY = Math.max(...elements.map((item) => item.y + item.h));
    const shellWidth =
      viewport === "mobile" ? 390 : viewport === "tablet" ? 834 : 1440;
    elements.unshift({
      kind: viewport === "mobile" ? "phone" : "browser",
      x: Math.max(0, minX - 24),
      y: Math.max(0, minY - 24),
      w: Math.min(1600, Math.max(shellWidth, maxX + 48)),
      h: Math.max(viewport === "mobile" ? 844 : 900, maxY + 48),
      label: title,
      detail: title,
      color: "zinc",
    });
  }
  return { title, viewport, elements };
}
