import { z } from "zod";

export const DIAGRAM_SHAPES = [
  "rect",
  "rounded",
  "ellipse",
  "diamond",
] as const;
export type DiagramShape = (typeof DIAGRAM_SHAPES)[number];

/** Warna simpul; nama sama dengan palet Canvas supaya bisa dipindahkan ke sana. */
export const DIAGRAM_COLORS: Record<string, { fill: string; stroke: string }> =
  {
    zinc: { fill: "#f4f4f5", stroke: "#71717a" },
    blue: { fill: "#dbeafe", stroke: "#3b82f6" },
    emerald: { fill: "#d1fae5", stroke: "#10b981" },
    amber: { fill: "#fef3c7", stroke: "#f59e0b" },
    red: { fill: "#fee2e2", stroke: "#ef4444" },
    violet: { fill: "#ede9fe", stroke: "#8b5cf6" },
  };

export type DiagramNode = {
  id: string;
  label: string;
  shape: DiagramShape;
  color: string;
  x: number;
  y: number;
};
export type DiagramEdge = { from: string; to: string; label: string };
export type DiagramLayout = "flow" | "radial" | "organic" | "grid";
export type Diagram = {
  title: string;
  layout?: DiagramLayout;
  nodes: DiagramNode[];
  edges: DiagramEdge[];
};

export const NODE_W = 170;
export const NODE_H = 64;
const GAP_X = 40;
const GAP_Y = 56;
const MAX_NODES = 40;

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
const answerSchema = z.object({
  title: text.optional(),
  nodes: z
    .array(
      z.object({
        id: text,
        label: text.optional(),
        shape: z.string().optional(),
        color: z.string().optional(),
        x: coordinate,
        y: coordinate,
      }),
    )
    .min(1),
  edges: z
    .array(
      z.object({
        from: text,
        to: text,
        label: text.nullish(),
      }),
    )
    .optional(),
  layout: z.string().optional(),
});

/**
 * Menaruh simpul per lapis dari atas ke bawah: lapis sebuah simpul adalah
 * jarak terjauhnya dari simpul awal. Panah balik (siklus) diabaikan saat
 * menghitung lapis supaya perulangan tidak membuat hitungan tak berujung.
 */
export function layoutDiagram(
  nodes: DiagramNode[],
  edges: DiagramEdge[],
  layout: DiagramLayout = "flow",
): DiagramNode[] {
  const known = new Set(nodes.map((node) => node.id));
  const next = new Map<string, string[]>();
  for (const edge of edges) {
    if (!known.has(edge.from) || !known.has(edge.to)) continue;
    next.set(edge.from, [...(next.get(edge.from) ?? []), edge.to]);
  }
  // Telusuri dari simpul pertama; panah ke simpul yang masih di jalur yang
  // sedang ditelusuri adalah panah balik dan tidak ikut menentukan lapis.
  const state = new Map<string, "open" | "done">();
  const forward: DiagramEdge[] = [];
  const visit = (start: string) => {
    const stack = [{ id: start, at: 0 }];
    state.set(start, "open");
    while (stack.length > 0) {
      const top = stack[stack.length - 1];
      const to = (next.get(top.id) ?? [])[top.at];
      if (to === undefined) {
        state.set(top.id, "done");
        stack.pop();
        continue;
      }
      top.at += 1;
      if (state.get(to) === "open") continue;
      forward.push({ from: top.id, to, label: "" });
      if (!state.has(to)) {
        state.set(to, "open");
        stack.push({ id: to, at: 0 });
      }
    }
  };
  for (const node of nodes) if (!state.has(node.id)) visit(node.id);

  const layer = new Map(nodes.map((node) => [node.id, 0]));
  for (let pass = 0; pass < nodes.length; pass += 1) {
    let moved = false;
    for (const edge of forward) {
      const from = layer.get(edge.from) ?? 0;
      if ((layer.get(edge.to) ?? 0) < from + 1) {
        layer.set(edge.to, from + 1);
        moved = true;
      }
    }
    if (!moved) break;
  }
  const rows = new Map<number, DiagramNode[]>();
  for (const node of nodes) {
    const at = layer.get(node.id) ?? 0;
    rows.set(at, [...(rows.get(at) ?? []), node]);
  }
  const ordered = [...rows.keys()].sort((a, b) => a - b);
  const widest = Math.max(...[...rows.values()].map((row) => row.length));
  const full = widest * NODE_W + (widest - 1) * GAP_X;
  const placed: DiagramNode[] = [];
  ordered.forEach((key, rowIndex) => {
    const row = rows.get(key) ?? [];
    const width = row.length * NODE_W + (row.length - 1) * GAP_X;
    row.forEach((node, index) => {
      placed.push({
        ...node,
        x: Math.round((full - width) / 2 + index * (NODE_W + GAP_X)),
        y: rowIndex * (NODE_H + GAP_Y),
      });
    });
  });
  if (layout === "grid") {
    const columns = Math.ceil(Math.sqrt(nodes.length));
    return nodes.map((node, index) => ({
      ...node,
      x: (index % columns) * (NODE_W + GAP_X),
      y: Math.floor(index / columns) * (NODE_H + GAP_Y),
    }));
  }
  if (layout === "organic") {
    // Komposisi bebas tetapi tetap stabil: tiap lapis digeser bergantian dan
    // simpul tidak lagi berada pada grid yang kaku seperti template flowchart.
    return placed.map((node, index) => {
      const row = Math.round(node.y / (NODE_H + GAP_Y));
      return {
        ...node,
        x: node.x + (row % 2 === 0 ? -1 : 1) * ((index % 3) * 18 + 14),
        y: node.y + ((index * 23) % 34) - 17,
      };
    });
  }
  return placed;
}

/** Susunan radial untuk mind map/peta konsep: pusat, lalu cincin kedalaman. */
function layoutRadial(
  nodes: DiagramNode[],
  edges: DiagramEdge[],
): DiagramNode[] {
  if (nodes.length === 0) return [];
  const center = nodes[0];
  const depth = new Map<string, number>([[center.id, 0]]);
  let changed = true;
  for (let pass = 0; pass < nodes.length && changed; pass += 1) {
    changed = false;
    for (const edge of edges) {
      const from = depth.get(edge.from);
      const to = depth.get(edge.to);
      if (from !== undefined && (to === undefined || to > from + 1)) {
        depth.set(edge.to, from + 1);
        changed = true;
      }
    }
  }
  const rings = new Map<number, DiagramNode[]>();
  for (const node of nodes.slice(1)) {
    const ring = Math.min(depth.get(node.id) ?? 1, 3);
    rings.set(ring, [...(rings.get(ring) ?? []), node]);
  }
  const cx = 430;
  const cy = 260;
  const placed: DiagramNode[] = [
    { ...center, x: cx - NODE_W / 2, y: cy - NODE_H / 2 },
  ];
  for (const [ring, ringNodes] of [...rings.entries()].sort(
    (a, b) => a[0] - b[0],
  )) {
    // Lebar cincin mengikuti jumlah cabang; mind map padat tidak boleh
    // menumpuk label satu sama lain.
    const radiusX = Math.max(
      230 + ring * 95,
      Math.ceil((ringNodes.length * (NODE_W + 42)) / (Math.PI * 2)),
    );
    const radiusY = Math.max(105 + ring * 62, Math.round(radiusX * 0.46));
    ringNodes.forEach((node, index) => {
      const angle =
        (Math.PI * 2 * index) / ringNodes.length - Math.PI / 2 + ring * 0.37;
      placed.push({
        ...node,
        x: Math.round(cx + Math.cos(angle) * radiusX - NODE_W / 2),
        y: Math.round(cy + Math.sin(angle) * radiusY - NODE_H / 2),
      });
    });
  }
  return placed;
}

/** Membaca jawaban model (JSON, boleh dibungkus teks atau pagar kode). */
export function parseDiagram(answer: string, fallback: string): Diagram | null {
  const start = answer.indexOf("{");
  const end = answer.lastIndexOf("}");
  if (start < 0 || end <= start) return null;
  let raw: unknown;
  try {
    raw = JSON.parse(answer.slice(start, end + 1));
  } catch {
    return null;
  }
  const parsed = answerSchema.safeParse(raw);
  if (!parsed.success) return null;

  const seen = new Set<string>();
  const nodes: DiagramNode[] = [];
  for (const node of parsed.data.nodes.slice(0, MAX_NODES)) {
    if (seen.has(node.id)) continue;
    seen.add(node.id);
    const shape = DIAGRAM_SHAPES.find((item) => item === node.shape);
    nodes.push({
      id: node.id,
      label: (node.label ?? node.id).trim().slice(0, 120),
      shape: shape ?? "rounded",
      color: node.color && node.color in DIAGRAM_COLORS ? node.color : "zinc",
      x: 0,
      y: 0,
    });
  }
  const edges = (parsed.data.edges ?? [])
    .filter((edge) => seen.has(edge.from) && seen.has(edge.to))
    .map((edge) => ({
      from: edge.from,
      to: edge.to,
      label: (edge.label ?? "").trim().slice(0, 40),
    }));
  const layouts: DiagramLayout[] = ["flow", "radial", "organic", "grid"];
  const layout = layouts.find((item) => item === parsed.data.layout) ?? "flow";
  // Model boleh memilih koordinat sendiri untuk komposisi canvas yang lebih
  // kreatif. Koordinat hanya dipakai bila lengkap untuk semua simpul; kalau
  // setengah-setengah, Vestra jatuh ke layout topologi supaya tidak bertumpuk.
  const rawPositions = new Map<string, { x: number; y: number }>();
  for (const raw of parsed.data.nodes) {
    if (
      !rawPositions.has(raw.id) &&
      typeof raw.x === "number" &&
      typeof raw.y === "number"
    )
      rawPositions.set(raw.id, { x: Math.round(raw.x), y: Math.round(raw.y) });
  }
  const explicit =
    nodes.length > 0 && nodes.every((node) => rawPositions.has(node.id))
      ? nodes.map((node) => ({ ...node, ...rawPositions.get(node.id) }))
      : layout === "radial"
        ? layoutRadial(nodes, edges)
        : layoutDiagram(nodes, edges, layout);
  return {
    title: (parsed.data.title ?? fallback).trim().slice(0, 80),
    layout,
    nodes: explicit,
    edges,
  };
}

/** Memecah label menjadi paling banyak tiga baris yang muat di dalam simpul. */
export function wrapLabel(label: string, width = 22): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of label.split(/\s+/).filter(Boolean)) {
    const next = line ? `${line} ${word}` : word;
    if (next.length > width && line) {
      lines.push(line);
      line = word;
    } else line = next;
  }
  if (line) lines.push(line);
  if (lines.length <= 3) return lines;
  return [...lines.slice(0, 2), `${lines[2].slice(0, width - 1)}…`];
}

export type Box = { x: number; y: number; w: number; h: number };

export function diagramBounds(diagram: Diagram, pad = 28): Box {
  if (diagram.nodes.length === 0) return { x: 0, y: 0, w: 400, h: 240 };
  const xs = diagram.nodes.map((node) => node.x);
  const ys = diagram.nodes.map((node) => node.y);
  const left = Math.min(...xs) - pad;
  const top = Math.min(...ys) - pad;
  return {
    x: left,
    y: top,
    w: Math.max(...xs) + NODE_W + pad - left,
    h: Math.max(...ys) + NODE_H + pad - top,
  };
}

/** Titik di tepi kotak simpul pada garis menuju `toward` (pusat simpul lain). */
function edgePoint(
  node: DiagramNode,
  toward: { x: number; y: number },
): { x: number; y: number } {
  const cx = node.x + NODE_W / 2;
  const cy = node.y + NODE_H / 2;
  const dx = toward.x - cx;
  const dy = toward.y - cy;
  if (dx === 0 && dy === 0) return { x: cx, y: cy };
  const scale = Math.min(
    dx === 0 ? Number.POSITIVE_INFINITY : NODE_W / 2 / Math.abs(dx),
    dy === 0 ? Number.POSITIVE_INFINITY : NODE_H / 2 / Math.abs(dy),
  );
  return { x: cx + dx * scale, y: cy + dy * scale };
}

export function edgeLine(
  from: DiagramNode,
  to: DiagramNode,
): { x1: number; y1: number; x2: number; y2: number } {
  const a = edgePoint(from, { x: to.x + NODE_W / 2, y: to.y + NODE_H / 2 });
  const b = edgePoint(to, { x: from.x + NODE_W / 2, y: from.y + NODE_H / 2 });
  return { x1: a.x, y1: a.y, x2: b.x, y2: b.y };
}

/** Simpul baru di bawah `after` (atau di bawah semuanya) dengan id yang unik. */
export function addNode(diagram: Diagram, after: string | null): Diagram {
  let number = diagram.nodes.length + 1;
  while (diagram.nodes.some((node) => node.id === `n${number}`)) number += 1;
  const parent = diagram.nodes.find((node) => node.id === after);
  const bounds = diagramBounds(diagram, 0);
  const node: DiagramNode = {
    id: `n${number}`,
    label: "",
    shape: "rounded",
    color: "zinc",
    x: parent ? parent.x : bounds.x,
    y: (parent ? parent.y : bounds.y + bounds.h - NODE_H) + NODE_H + GAP_Y,
  };
  // Geser ke kanan bila tempatnya sudah dipakai simpul lain.
  while (
    diagram.nodes.some(
      (other) =>
        Math.abs(other.x - node.x) < NODE_W &&
        Math.abs(other.y - node.y) < NODE_H,
    )
  )
    node.x += NODE_W + GAP_X;
  return {
    ...diagram,
    nodes: [...diagram.nodes, node],
    edges: parent
      ? [...diagram.edges, { from: parent.id, to: node.id, label: "" }]
      : diagram.edges,
  };
}

export function removeNode(diagram: Diagram, id: string): Diagram {
  return {
    ...diagram,
    nodes: diagram.nodes.filter((node) => node.id !== id),
    edges: diagram.edges.filter((edge) => edge.from !== id && edge.to !== id),
  };
}

/** Diagram sebagai teks Markdown: daftar langkah lalu daftar panah. */
export function diagramText(diagram: Diagram): string {
  const name = (id: string) =>
    diagram.nodes.find((node) => node.id === id)?.label || id;
  const steps = diagram.nodes.map((node) => `- ${node.label || node.id}`);
  const arrows = diagram.edges.map(
    (edge) =>
      `- ${name(edge.from)} → ${name(edge.to)}${edge.label ? ` (${edge.label})` : ""}`,
  );
  return [...steps, ...(arrows.length > 0 ? ["", ...arrows] : [])].join("\n");
}
