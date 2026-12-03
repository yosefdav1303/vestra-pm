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

function coordinateValue(
  value: number | null | undefined,
  fallback: number,
): number {
  return typeof value === "number" && value >= -2000 && value <= 20000
    ? Math.round(value)
    : fallback;
}

const STRUCTURAL_KINDS = new Set<UiElementKind>([
  "sidebar",
  "nav",
  "header",
  "hero",
  "button",
  "input",
  "card",
  "image",
  "chart",
  "table",
  "metric",
  "list",
  "progress",
  "tabs",
]);

function intersects(a: UiElement, b: UiElement): boolean {
  return (
    Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) > 4 &&
    Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > 4
  );
}

const CONTAINER_KINDS = new Set<UiElementKind>([
  "frame",
  "browser",
  "phone",
  "sidebar",
  "nav",
  "header",
  "hero",
  "card",
  "image",
  "chart",
  "table",
  "metric",
  "list",
  "tabs",
]);

function overlapArea(a: UiElement, b: UiElement): number {
  return (
    Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) *
    Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y))
  );
}

function mostlyInside(inner: UiElement, outer: UiElement): boolean {
  const innerArea = Math.max(1, inner.w * inner.h);
  return overlapArea(inner, outer) / innerArea > 0.62;
}

/** Parent-child composition is intentional in high-fidelity UI: a button,
 * metric or table row often sits inside a card/browser shell. Only collisions
 * between sibling blocks count as layout defects. */
function collision(a: UiElement, b: UiElement): boolean {
  if (!intersects(a, b)) return false;
  if (CONTAINER_KINDS.has(a.kind) && mostlyInside(b, a)) return false;
  if (CONTAINER_KINDS.has(b.kind) && mostlyInside(a, b)) return false;
  return true;
}

/** Model sering memberi koordinat komponen yang bertumpuk; turunkan komponen
 * yang lebih bawah agar tetap berada pada grid visual yang bersih. */
function resolveStructuralOverlaps(elements: UiElement[]) {
  const structural = elements.filter((item) => STRUCTURAL_KINDS.has(item.kind));
  for (let pass = 0; pass < 4; pass += 1) {
    let moved = false;
    structural.sort((a, b) => a.y - b.y || a.x - b.x);
    for (let index = 1; index < structural.length; index += 1) {
      const item = structural[index];
      for (const other of structural.slice(0, index)) {
        if (!collision(item, other)) continue;
        const nextY = other.y + other.h + 16;
        if (item.y < nextY) {
          item.y = nextY;
          moved = true;
        }
      }
    }
    if (!moved) break;
  }
}

function minimumHeight(
  kind: UiElementKind,
  detail: string | undefined,
  items: string[] | undefined,
): number {
  const rows = items?.length ?? 0;
  if (kind === "sidebar") return Math.max(120, 54 + rows * 31);
  if (kind === "nav") return 46;
  if (kind === "hero") return detail ? 118 : 76;
  if (kind === "header" || kind === "heading") return detail ? 82 : 42;
  if (kind === "text") return detail ? 58 : 28;
  if (kind === "button") return 40;
  if (kind === "input") return 42;
  if (kind === "card") return Math.max(72, 52 + rows * 25);
  if (kind === "image") return 96;
  if (kind === "chart") return 140;
  if (kind === "table") return Math.max(92, 52 + rows * 30);
  if (kind === "avatar") return 32;
  if (kind === "badge") return 24;
  if (kind === "metric") return 78;
  if (kind === "list") return Math.max(64, 52 + rows * 28);
  if (kind === "progress") return 48;
  if (kind === "tabs") return 42;
  if (kind === "divider") return 8;
  return 48;
}

function shellKind(kind: UiElementKind): boolean {
  return kind === "frame" || kind === "browser" || kind === "phone";
}

function fitShell(elements: UiElement[]) {
  const shells = elements.filter((item) => shellKind(item.kind));
  if (shells.length !== 1) return;
  const shell = shells[0];
  const content = elements.filter((item) => item !== shell);
  const maxX = Math.max(...content.map((item) => item.x + item.w));
  const maxY = Math.max(...content.map((item) => item.y + item.h));
  shell.w = Math.max(shell.w, maxX - shell.x + 24);
  shell.h = Math.max(shell.h, maxY - shell.y + 24);
}

export type UiDesignReview = {
  design: UiDesign;
  repaired: number;
  issues: string[];
};

function overlapCount(elements: UiElement[]): number {
  const structural = elements.filter((item) => STRUCTURAL_KINDS.has(item.kind));
  let count = 0;
  for (let index = 0; index < structural.length; index += 1) {
    for (const other of structural.slice(0, index)) {
      if (collision(structural[index], other)) count += 1;
    }
  }
  return count;
}

/** Review visual deterministic sebelum mockup ditulis ke Canvas. Ini bukan
 * screenshot AI, tetapi feedback loop geometris: overlap diturunkan, koordinat
 * negatif digeser masuk artboard, dan shell dipastikan memuat kontennya. */
export function reviewUiDesign(input: UiDesign): UiDesignReview {
  const design: UiDesign = {
    ...input,
    elements: input.elements.map((item) => ({
      ...item,
      items: item.items ? [...item.items] : undefined,
    })),
  };
  const issues: string[] = [];
  let repaired = overlapCount(design.elements);
  if (repaired) issues.push(`${repaired} overlapping components`);
  resolveStructuralOverlaps(design.elements);
  const minX = Math.min(...design.elements.map((item) => item.x));
  const minY = Math.min(...design.elements.map((item) => item.y));
  if (minX < 0 || minY < 0) {
    const shiftX = minX < 0 ? -minX + 12 : 0;
    const shiftY = minY < 0 ? -minY + 12 : 0;
    for (const item of design.elements) {
      item.x += shiftX;
      item.y += shiftY;
    }
    repaired += 1;
    issues.push("out-of-canvas coordinates");
  }
  fitShell(design.elements);
  const remaining = overlapCount(design.elements);
  if (remaining) issues.push(`${remaining} overlaps need manual review`);
  return { design, repaired, issues };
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
    .map((item) => {
      const kind = kindOf(item.kind ?? item.type);
      const label = (item.label ?? item.text ?? "").trim().slice(0, 180);
      const detail = item.detail?.trim().slice(0, 260) || undefined;
      const items = item.items
        ?.map((entry) => entry.trim().slice(0, 90))
        .filter(Boolean)
        .slice(0, 8);
      return {
        kind,
        x: coordinateValue(item.x, 0),
        y: coordinateValue(item.y, 0),
        w: dimension(item.w, 120),
        h: Math.max(dimension(item.h, 48), minimumHeight(kind, detail, items)),
        label,
        detail,
        items,
        variant: item.variant?.trim().slice(0, 40) || undefined,
        color: item.color?.trim() || "zinc",
      };
    })
    .filter(
      (item) =>
        shellKind(item.kind) ||
        item.label ||
        item.detail ||
        Boolean(item.items?.length),
    );
  if (!elements.length) return null;
  resolveStructuralOverlaps(elements);
  const viewport = viewportRaw.includes("mobile")
    ? ("mobile" as const)
    : viewportRaw.includes("tablet")
      ? ("tablet" as const)
      : ("desktop" as const);
  const title = (parsed.data.title ?? fallback).trim().slice(0, 90) || fallback;
  const hasShell = elements.some((item) => shellKind(item.kind));
  if (!hasShell) {
    const minX = Math.min(...elements.map((item) => item.x));
    const minY = Math.min(...elements.map((item) => item.y));
    const maxX = Math.max(...elements.map((item) => item.x + item.w));
    const maxY = Math.max(...elements.map((item) => item.y + item.h));
    const shellWidth =
      viewport === "mobile" ? 390 : viewport === "tablet" ? 834 : 1440;
    const shellX = Math.max(0, minX - 24);
    const shellY = Math.max(0, minY - 24);
    elements.unshift({
      kind: viewport === "mobile" ? "phone" : "browser",
      x: shellX,
      y: shellY,
      w: Math.min(1600, Math.max(shellWidth, maxX - shellX + 48)),
      h: Math.max(viewport === "mobile" ? 844 : 900, maxY - shellY + 48),
      label: title,
      detail: title,
      color: "zinc",
    });
  }
  fitShell(elements);
  return { title, viewport, elements };
}
