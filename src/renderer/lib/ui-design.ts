import { z } from "zod";

export const UI_ELEMENT_KINDS = [
  "frame",
  "text",
  "button",
  "input",
  "image",
  "card",
  "nav",
  "chart",
  "table",
  "avatar",
] as const;
export type UiElementKind = (typeof UI_ELEMENT_KINDS)[number];

export type UiElement = {
  kind: UiElementKind;
  x: number;
  y: number;
  w: number;
  h: number;
  label: string;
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
        color: z.string().optional(),
      }),
    )
    .min(1),
});

function kindOf(value: string | undefined): UiElementKind {
  const normalized = (value ?? "").toLowerCase();
  return UI_ELEMENT_KINDS.includes(normalized as UiElementKind)
    ? (normalized as UiElementKind)
    : "card";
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
  const elements = parsed.data.elements
    .slice(0, 80)
    .map((item) => ({
      kind: kindOf(item.kind ?? item.type),
      x: dimension(item.x, 0),
      y: dimension(item.y, 0),
      w: dimension(item.w, 120),
      h: dimension(item.h, 48),
      label: (item.label ?? item.text ?? "").trim().slice(0, 180),
      color: item.color?.trim() || "zinc",
    }))
    .filter((item) => item.kind === "frame" || item.label);
  return elements.length
    ? {
        title: (parsed.data.title ?? fallback).trim().slice(0, 90) || fallback,
        viewport: viewportRaw.includes("mobile")
          ? "mobile"
          : viewportRaw.includes("tablet")
            ? "tablet"
            : "desktop",
        elements,
      }
    : null;
}
