import {
  ArrowRight,
  CheckSquare,
  Circle,
  Diamond,
  Eraser,
  Frame,
  Link2,
  Loader2,
  Maximize,
  Minus,
  MousePointer2,
  PenLine,
  Plus,
  Square,
  StickyNote,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Button } from "@/renderer/components/ui/button";
import {
  useCanvasItems,
  useCreateCanvasItem,
  useDeleteCanvasItem,
  useUpdateCanvasItem,
} from "@/renderer/hooks/use-canvas";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import type { CanvasItem, Task } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";

type Camera = { x: number; y: number; zoom: number };
type Tool = "select" | "link" | "task" | "pen" | "shape" | "eraser";
type ShapeKind = "rect" | "ellipse" | "diamond" | "arrow";

// Sticky pastel ala mockup v-edgeless: kertas terang dengan teks gelap.
const STICKY_COLORS: Record<
  string,
  { bg: string; border: string; text: string }
> = {
  amber: {
    bg: "bg-[#fde68a]",
    border: "border-[#d4a017]/50",
    text: "text-[#1b1a28]",
  },
  emerald: {
    bg: "bg-[#a7f3d0]",
    border: "border-[#059669]/50",
    text: "text-[#1b1a28]",
  },
  red: {
    bg: "bg-[#fecaca]",
    border: "border-[#dc2626]/50",
    text: "text-[#1b1a28]",
  },
  zinc: {
    bg: "bg-[#e4e4e7]",
    border: "border-[#71717a]/50",
    text: "text-[#1b1a28]",
  },
};
const COLOR_ORDER = ["amber", "emerald", "red", "zinc"];

const PRIORITY_PILL: Record<string, string> = {
  high: "bg-red-950 text-red-300",
  medium: "bg-amber-950 text-amber-300",
  low: "bg-emerald-950 text-emerald-300",
};

const STROKE_HEX: Record<string, string> = {
  amber: "#fbbf24",
  emerald: "#34d399",
  red: "#f87171",
  zinc: "#d4d4d8",
};

const ZOOM_MIN = 0.3;
const ZOOM_MAX = 2;

function clampZoom(zoom: number) {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom));
}

export function CanvasPage() {
  const navigate = useNavigate();
  const itemsQuery = useCanvasItems();
  const tasksQuery = useTasks();
  const createItem = useCreateCanvasItem();
  const updateItem = useUpdateCanvasItem();
  const deleteItem = useDeleteCanvasItem();

  const viewportRef = useRef<HTMLDivElement>(null);
  const [camera, setCamera] = useState<Camera>({ x: 80, y: 60, zoom: 1 });
  const [tool, setTool] = useState<Tool>("select");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [linkFromId, setLinkFromId] = useState<number | null>(null);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const editingRef = useRef<{ id: number; text: string } | null>(null);
  const [penPoints, setPenPoints] = useState<Array<[number, number]> | null>(
    null,
  );
  const penRef = useRef<Array<[number, number]> | null>(null);
  const erasingRef = useRef(false);
  const erasedRef = useRef<Set<number>>(new Set());
  const [dragOffsets, setDragOffsets] = useState<
    Record<number, { x: number; y: number }>
  >({});
  const dragRef = useRef<{
    kind: "pan" | "item";
    pointerId: number;
    startX: number;
    startY: number;
    originX: number;
    originY: number;
    itemId?: number;
    item?: CanvasItem;
    moved: boolean;
  } | null>(null);

  // Snapshot terakhir yang diketahui per item. Setiap commit digabung di atas
  // snapshot ini — bukan di atas data query yang bisa basi — sehingga dua
  // commit berurutan tidak saling menimpa meski refresh daftar belum tiba.
  const latestRef = useRef<
    Record<
      number,
      {
        x: number;
        y: number;
        w: number;
        h: number;
        text: string;
        color: string;
      }
    >
  >({});

  const items = useMemo(() => itemsQuery.data ?? [], [itemsQuery.data]);
  const nodes = useMemo(
    () => items.filter((item) => item.kind !== "connector"),
    [items],
  );
  const connectors = useMemo(
    () => items.filter((item) => item.kind === "connector"),
    [items],
  );

  const tasks = useMemo(() => tasksQuery.data ?? [], [tasksQuery.data]);
  const taskById = useMemo(() => {
    const map = new Map<number, Task>();
    for (const task of tasks) map.set(task.id, task);
    return map;
  }, [tasks]);
  const activeTasks = useMemo(
    () =>
      tasks.filter(
        (task) => task.status !== "done" && task.status !== "cancelled",
      ),
    [tasks],
  );
  // Task yang sudah ada di canvas tidak perlu ditawarkan lagi.
  const placedTaskIds = useMemo(() => {
    const ids = new Set<number>();
    for (const node of nodes) {
      if (node.kind !== "task") continue;
      const id = Number(node.text);
      if (Number.isFinite(id)) ids.add(id);
    }
    return ids;
  }, [nodes]);
  const pickableTasks = useMemo(
    () =>
      activeTasks.filter((task) => !placedTaskIds.has(task.id)).slice(0, 12),
    [activeTasks, placedTaskIds],
  );

  const posOf = (item: CanvasItem) =>
    dragOffsets[item.id] ?? { x: item.x, y: item.y };

  const nodeById = useMemo(() => {
    const map = new Map<number, CanvasItem>();
    for (const node of nodes) map.set(node.id, node);
    return map;
  }, [nodes]);

  const centerWorld = () => {
    const rect = viewportRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (rect.width / 2 - camera.x) / camera.zoom,
      y: (rect.height / 2 - camera.y) / camera.zoom,
    };
  };

  const addNode = (kind: "sticky" | "frame") => {
    const center = centerWorld();
    createItem.mutate({
      kind,
      x: Math.round(center.x - (kind === "frame" ? 140 : 85)),
      y: Math.round(center.y - 60),
      w: kind === "frame" ? 280 : 170,
      h: 0,
      text: "",
      color: kind === "frame" ? "zinc" : "amber",
      fromId: null,
      toId: null,
    });
  };

  const addTaskCard = (task: Task) => {
    const center = centerWorld();
    createItem.mutate({
      kind: "task",
      x: Math.round(center.x - 100),
      y: Math.round(center.y - 40),
      w: 200,
      h: 0,
      text: String(task.id),
      color: "zinc",
      fromId: null,
      toId: null,
    });
    setTool("select");
  };

  const addShape = (shape: ShapeKind) => {
    const center = centerWorld();
    createItem.mutate({
      kind: "shape",
      x: Math.round(center.x - 80),
      y: Math.round(center.y - 50),
      w: shape === "arrow" ? 160 : 140,
      h: shape === "arrow" ? 60 : 100,
      text: shape,
      color: "amber",
      fromId: null,
      toId: null,
    });
    setTool("select");
  };

  const commitItem = (
    item: CanvasItem,
    patch: Partial<{ x: number; y: number; text: string; color: string }>,
  ) => {
    const base = latestRef.current[item.id] ?? {
      x: item.x,
      y: item.y,
      w: item.w,
      h: item.h,
      text: item.text,
      color: item.color,
    };
    const merged = { ...base, ...patch };
    latestRef.current[item.id] = merged;
    updateItem.mutate({ id: item.id, input: merged });
  };

  // Hapus item di titik pointer — dipakai saat klik maupun drag erase.
  const eraseAt = (clientX: number, clientY: number) => {
    const hit = document.elementFromPoint(clientX, clientY);
    const host = hit?.closest("[data-canvas-item]");
    if (!host) return;
    const id = Number(host.getAttribute("data-canvas-item"));
    if (!id || erasedRef.current.has(id)) return;
    erasedRef.current.add(id);
    deleteItem.mutate(id);
  };

  const onItemPointerDown = (event: React.PointerEvent, item: CanvasItem) => {
    if (item.kind === "connector") return;
    event.stopPropagation();
    if (tool === "eraser") {
      // Primary (0) atau ujung penghapus stylus (5) sama-sama erase.
      if (event.button !== 0 && event.button !== 5) return;
      erasedRef.current = new Set();
      eraseAt(event.clientX, event.clientY);
      erasingRef.current = true;
      // Capture ke viewport: pointerup di luar window/canvas tetap sampai dan
      // session erase tidak pernah nyangkut aktif.
      viewportRef.current?.setPointerCapture(event.pointerId);
      return;
    }
    if (tool === "pen") {
      beginStroke(event);
      return;
    }
    if (tool === "link") {
      if (linkFromId === null) {
        setLinkFromId(item.id);
      } else if (linkFromId !== item.id) {
        createItem.mutate({
          kind: "connector",
          x: 0,
          y: 0,
          w: 0,
          h: 0,
          text: "",
          color: "amber",
          fromId: linkFromId,
          toId: item.id,
        });
        setLinkFromId(null);
      }
      return;
    }
    setSelectedId(item.id);
    if (editingId === item.id) return;
    const start = posOf(item);
    dragRef.current = {
      kind: "item",
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: start.x,
      originY: start.y,
      itemId: item.id,
      item,
      moved: false,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const beginStroke = (event: React.PointerEvent) => {
    // Stroke baru tidak boleh mewarisi seleksi lama — kalau tidak, Delete
    // setelah menggambar bisa menghapus item lain yang tidak disengaja.
    setSelectedId(null);
    const rect = viewportRef.current?.getBoundingClientRect();
    if (!rect) return;
    const start: [number, number] = [
      (event.clientX - rect.left - camera.x) / camera.zoom,
      (event.clientY - rect.top - camera.y) / camera.zoom,
    ];
    penRef.current = [start];
    setPenPoints([start]);
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  };

  const onBackgroundPointerDown = (event: React.PointerEvent) => {
    if (editingId !== null) commitEditing();
    setSelectedId(null);
    if (tool === "link") setLinkFromId(null);
    if (tool === "eraser") {
      // Primary (0) atau ujung penghapus stylus (5) sama-sama erase.
      if (event.button !== 0 && event.button !== 5) return;
      erasedRef.current = new Set();
      erasingRef.current = true;
      eraseAt(event.clientX, event.clientY);
      event.currentTarget.setPointerCapture(event.pointerId);
      return;
    }
    if (tool === "pen") {
      beginStroke(event);
      return;
    }
    dragRef.current = {
      kind: "pan",
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: camera.x,
      originY: camera.y,
      moved: false,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const onPointerMove = (event: React.PointerEvent) => {
    if (erasingRef.current && tool === "eraser") {
      // Backstop: primary button sudah lepas (pointerup terlewat) — akhiri
      // session supaya gerakan tanpa klik tidak ikut menghapus.
      // Bit 1 = primary, bit 32 = tombol penghapus stylus.
      if (!(event.buttons & 33)) {
        erasingRef.current = false;
        erasedRef.current = new Set();
        return;
      }
      eraseAt(event.clientX, event.clientY);
      return;
    }
    if (penRef.current) {
      const rect = viewportRef.current?.getBoundingClientRect();
      if (!rect) return;
      const point: [number, number] = [
        (event.clientX - rect.left - camera.x) / camera.zoom,
        (event.clientY - rect.top - camera.y) / camera.zoom,
      ];
      const last = penRef.current[penRef.current.length - 1];
      if (Math.hypot(point[0] - last[0], point[1] - last[1]) > 1.5) {
        penRef.current = [...penRef.current, point];
        setPenPoints(penRef.current);
      }
      return;
    }
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const dx = event.clientX - drag.startX;
    const dy = event.clientY - drag.startY;
    if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
    if (!drag.moved) return;
    if (drag.kind === "pan") {
      setCamera((current) => ({
        ...current,
        x: drag.originX + dx,
        y: drag.originY + dy,
      }));
    } else if (drag.itemId != null) {
      setDragOffsets((current) => ({
        ...current,
        [drag.itemId as number]: {
          x: drag.originX + dx / camera.zoom,
          y: drag.originY + dy / camera.zoom,
        },
      }));
    }
  };

  const onPointerUp = (event: React.PointerEvent) => {
    if (erasingRef.current) {
      erasingRef.current = false;
      erasedRef.current = new Set();
      return;
    }
    if (penRef.current) {
      const points = penRef.current;
      penRef.current = null;
      setPenPoints(null);
      if (points.length > 1) {
        const xs = points.map((p) => p[0]);
        const ys = points.map((p) => p[1]);
        const minX = Math.min(...xs);
        const minY = Math.min(...ys);
        const pad = 4;
        createItem.mutate({
          kind: "stroke",
          x: Math.round(minX - pad),
          y: Math.round(minY - pad),
          w: Math.round(Math.max(...xs) - minX + pad * 2),
          h: Math.round(Math.max(...ys) - minY + pad * 2),
          text: JSON.stringify(
            points.map((p) => [p[0] - minX + pad, p[1] - minY + pad]),
          ),
          color: "amber",
          fromId: null,
          toId: null,
        });
      }
      return;
    }
    const drag = dragRef.current;
    dragRef.current = null;
    if (!drag || drag.pointerId !== event.pointerId) return;
    if (
      drag.kind === "item" &&
      drag.itemId != null &&
      drag.item &&
      drag.moved
    ) {
      const offset = dragOffsets[drag.itemId];
      if (offset) {
        commitItem(drag.item, {
          x: Math.round(offset.x),
          y: Math.round(offset.y),
        });
      }
    }
    if (drag.kind === "item" && drag.itemId != null) {
      setDragOffsets((current) => {
        const next = { ...current };
        delete next[drag.itemId as number];
        return next;
      });
    }
  };

  const startEditing = (item: CanvasItem) => {
    if (item.kind !== "sticky" && item.kind !== "frame") return;
    editingRef.current = { id: item.id, text: item.text };
    setEditingId(item.id);
    setEditText(item.text);
  };

  const commitEditing = () => {
    const editing = editingRef.current;
    editingRef.current = null;
    setEditingId(null);
    if (!editing) return;
    const item = nodeById.get(editing.id);
    if (item && editing.text !== item.text) {
      commitItem(item, { text: editing.text });
    }
  };

  const removeSelected = () => {
    if (selectedId === null) return;
    deleteItem.mutate(selectedId);
    setSelectedId(null);
  };

  const fitView = () => {
    const rect = viewportRef.current?.getBoundingClientRect();
    if (!rect || nodes.length === 0) {
      setCamera({ x: 80, y: 60, zoom: 1 });
      return;
    }
    let minX = Number.POSITIVE_INFINITY;
    let minY = Number.POSITIVE_INFINITY;
    let maxX = Number.NEGATIVE_INFINITY;
    let maxY = Number.NEGATIVE_INFINITY;
    for (const node of nodes) {
      const pos = posOf(node);
      const el = viewportRef.current?.querySelector<HTMLElement>(
        `[data-canvas-item="${node.id}"]`,
      );
      const renderedHeight = el ? el.offsetHeight : 120;
      minX = Math.min(minX, pos.x);
      minY = Math.min(minY, pos.y);
      maxX = Math.max(maxX, pos.x + node.w);
      maxY = Math.max(maxY, pos.y + renderedHeight);
    }
    const width = Math.max(1, maxX - minX + 80);
    const height = Math.max(1, maxY - minY + 80);
    const zoom = clampZoom(
      Math.min(rect.width / width, rect.height / height, 1.5),
    );
    setCamera({
      x: rect.width / 2 - ((minX + maxX) / 2) * zoom,
      y: rect.height / 2 - ((minY + maxY) / 2) * zoom,
      zoom,
    });
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (editingId !== null) return;
      if (
        (event.key === "Delete" || event.key === "Backspace") &&
        selectedId !== null
      ) {
        const target = event.target as HTMLElement | null;
        if (
          target &&
          (target.tagName === "INPUT" || target.tagName === "TEXTAREA")
        )
          return;
        event.preventDefault();
        deleteItem.mutate(selectedId);
        setSelectedId(null);
      }
      if (event.key === "Escape") {
        setSelectedId(null);
        setLinkFromId(null);
        setTool("select");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedId, editingId, deleteItem.mutate]);

  const selectedItem =
    selectedId !== null
      ? (nodeById.get(selectedId) ??
        connectors.find((c) => c.id === selectedId) ??
        null)
      : null;

  // Tinggi render aktual item (fallback estimasi per kind bila belum ter-render).
  const heightOf = (item: CanvasItem) => {
    const el = viewportRef.current?.querySelector<HTMLElement>(
      `[data-canvas-item="${item.id}"]`,
    );
    if (el) return el.offsetHeight;
    if (item.kind === "stroke" || item.kind === "shape") return item.h;
    return item.kind === "frame" ? 110 : item.kind === "task" ? 90 : 84;
  };

  // Konektor ala mockup: keluar dari tengah edge terdekat (kanan/kiri untuk
  // jarak horizontal dominan, atas/bawah untuk vertikal) dengan tangen lurus,
  // bukan center-to-center diagonal.
  const connectorPath = (connector: CanvasItem) => {
    const from =
      connector.fromId != null ? nodeById.get(connector.fromId) : undefined;
    const to =
      connector.toId != null ? nodeById.get(connector.toId) : undefined;
    if (!from || !to) return null;
    const fp = posOf(from);
    const tp = posOf(to);
    const fh = heightOf(from);
    const th = heightOf(to);
    const fcx = fp.x + from.w / 2;
    const fcy = fp.y + fh / 2;
    const tcx = tp.x + to.w / 2;
    const tcy = tp.y + th / 2;
    const dx = tcx - fcx;
    const dy = tcy - fcy;
    let x1: number;
    let y1: number;
    let x2: number;
    let y2: number;
    let c1x: number;
    let c1y: number;
    let c2x: number;
    let c2y: number;
    // Kartu yang interval-nya overlap di satu sumbu tidak boleh dirutekan
    // lewat edge sumbu itu — kurvanya akan berbalik ke belakang kartu. Pilih
    // sumbu routing dari overlap dulu, baru dari offset dominan.
    const overlapX =
      Math.min(fp.x + from.w, tp.x + to.w) - Math.max(fp.x, tp.x) > 0;
    const overlapY = Math.min(fp.y + fh, tp.y + th) - Math.max(fp.y, tp.y) > 0;
    let horizontal: boolean;
    if (overlapX && !overlapY) horizontal = false;
    else if (overlapY && !overlapX) horizontal = true;
    else horizontal = Math.abs(dx) >= Math.abs(dy);
    if (horizontal) {
      const dir = dx >= 0 ? 1 : -1;
      x1 = fcx + (dir * from.w) / 2;
      y1 = fcy;
      x2 = tcx - (dir * to.w) / 2;
      y2 = tcy;
      const bend = Math.max(40, Math.abs(dx) / 2);
      c1x = x1 + dir * bend;
      c1y = y1;
      c2x = x2 - dir * bend;
      c2y = y2;
    } else {
      const dir = dy >= 0 ? 1 : -1;
      x1 = fcx;
      y1 = fcy + (dir * fh) / 2;
      x2 = tcx;
      y2 = tcy - (dir * th) / 2;
      const bend = Math.max(40, Math.abs(dy) / 2);
      c1x = x1;
      c1y = y1 + dir * bend;
      c2x = x2;
      c2y = y2 - dir * bend;
    }
    return `M ${x1} ${y1} C ${c1x} ${c1y}, ${c2x} ${c2y}, ${x2} ${y2}`;
  };

  const toolButton = (
    id: Tool | "sticky" | "frame",
    icon: React.ReactNode,
    label: string,
  ) => {
    const active =
      (id === "select" && tool === "select") ||
      (id === "link" && tool === "link") ||
      (id === "task" && tool === "task") ||
      (id === "pen" && tool === "pen") ||
      (id === "shape" && tool === "shape") ||
      (id === "eraser" && tool === "eraser");
    return (
      <button
        type="button"
        title={label}
        aria-label={label}
        className={cn(
          "grid size-9 place-items-center rounded-[9px] text-muted-foreground transition-colors hover:bg-secondary/70 hover:text-foreground",
          active && "bg-amber-400/15 text-amber-300",
        )}
        onClick={() => {
          if (id === "sticky") addNode("sticky");
          else if (id === "frame") addNode("frame");
          else {
            setTool(id as Tool);
            setLinkFromId(null);
          }
        }}
      >
        {icon}
      </button>
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div
        ref={viewportRef}
        className={cn(
          "relative min-h-0 flex-1 touch-none select-none overflow-hidden rounded-xl border border-border/70 bg-[#0d0d10]",
          tool === "link" || tool === "eraser"
            ? "cursor-crosshair"
            : "cursor-default",
        )}
        style={{
          backgroundImage:
            "radial-gradient(circle, rgba(255,255,255,0.07) 1px, transparent 1px)",
          backgroundSize: `${24 * camera.zoom}px ${24 * camera.zoom}px`,
          backgroundPosition: `${camera.x}px ${camera.y}px`,
        }}
        onPointerDown={onBackgroundPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
      >
        {itemsQuery.isLoading ? (
          <div className="grid h-full place-items-center text-muted-foreground">
            <Loader2 className="size-5 animate-spin" />
          </div>
        ) : null}

        {/* Topbar ala mockup: nama dokumen + toggle Page/Edgeless */}
        <div
          className="absolute left-1/2 top-3 z-10 flex -translate-x-1/2 items-center gap-2.5 rounded-[12px] border border-border/70 bg-card/90 px-3 py-1.5 shadow-lg shadow-black/30 backdrop-blur"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <span className="px-1 text-[12.5px] font-semibold">Canvas</span>
          <div className="flex rounded-[8px] bg-secondary/60 p-0.5">
            <button
              type="button"
              className="rounded-[6px] px-2.5 py-1 text-[10.5px] text-muted-foreground transition-colors hover:text-foreground"
              onClick={() => navigate("/notes")}
            >
              Page
            </button>
            <button
              type="button"
              className="rounded-[6px] bg-card px-2.5 py-1 text-[10.5px] font-semibold text-foreground shadow-sm"
            >
              Edgeless
            </button>
          </div>
          {selectedItem &&
          (selectedItem.kind === "sticky" || selectedItem.kind === "frame") ? (
            <div className="flex items-center gap-1 border-l border-border/60 pl-2">
              {COLOR_ORDER.map((color) => (
                <button
                  key={color}
                  type="button"
                  aria-label={`Warna ${color}`}
                  className={cn(
                    "size-4 rounded-full border",
                    color === "amber" && "border-amber-400/70 bg-amber-300",
                    color === "emerald" &&
                      "border-emerald-400/70 bg-emerald-300",
                    color === "red" && "border-red-400/70 bg-red-300",
                    color === "zinc" && "border-zinc-400/70 bg-zinc-300",
                    selectedItem.color === color && "ring-2 ring-foreground/60",
                  )}
                  onClick={() => commitItem(selectedItem, { color })}
                />
              ))}
            </div>
          ) : null}
        </div>

        {/* Toolbar vertikal kiri ala mockup */}
        <div
          className="absolute left-3 top-1/2 z-10 flex -translate-y-1/2 flex-col gap-1 rounded-[14px] border border-border/70 bg-card/90 p-1.5 shadow-lg shadow-black/30 backdrop-blur"
          onPointerDown={(event) => event.stopPropagation()}
        >
          {toolButton("select", <MousePointer2 className="size-4" />, "Pilih")}
          {toolButton(
            "sticky",
            <StickyNote className="size-4" />,
            "Tambah sticky",
          )}
          {toolButton("frame", <Frame className="size-4" />, "Tambah frame")}
          {toolButton(
            "task",
            <CheckSquare className="size-4" />,
            "Tambah task card",
          )}
          {toolButton(
            "pen",
            <PenLine className="size-4" />,
            "Gambar bebas (pen)",
          )}
          {toolButton("shape", <Square className="size-4" />, "Tambah shape")}
          {toolButton(
            "eraser",
            <Eraser className="size-4" />,
            "Penghapus — klik atau seret melewati item untuk menghapus",
          )}
          {toolButton("link", <Link2 className="size-4" />, "Hubungkan")}
          <span className="mx-1 h-px bg-border/70" />
          <button
            type="button"
            title="Hapus item terpilih"
            aria-label="Hapus item terpilih"
            disabled={selectedId === null || deleteItem.isPending}
            className="grid size-9 place-items-center rounded-[9px] text-muted-foreground transition-colors hover:bg-red-400/15 hover:text-red-300 disabled:opacity-40"
            onClick={removeSelected}
          >
            <Trash2 className="size-4" />
          </button>
        </div>

        {/* Task picker saat tool task aktif */}
        {tool === "shape" ? (
          <div
            className="absolute left-16 top-1/2 z-10 w-[200px] -translate-y-1/2 rounded-[12px] border border-border/70 bg-card/95 p-2 shadow-xl shadow-black/40 backdrop-blur"
            onPointerDown={(event) => event.stopPropagation()}
          >
            <p className="px-1.5 pb-1.5 text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              Taruh shape di canvas
            </p>
            <div className="grid grid-cols-2 gap-1">
              {(
                [
                  ["rect", Square, "Kotak"],
                  ["ellipse", Circle, "Lingkaran"],
                  ["diamond", Diamond, "Diamond"],
                  ["arrow", ArrowRight, "Panah"],
                ] as Array<[ShapeKind, typeof Square, string]>
              ).map(([kind, Icon, label]) => (
                <button
                  key={kind}
                  type="button"
                  className="flex flex-col items-center gap-1 rounded-[8px] px-2 py-2.5 text-[11px] text-muted-foreground transition-colors hover:bg-secondary/70 hover:text-foreground"
                  onClick={() => addShape(kind)}
                >
                  <Icon className="size-5" />
                  {label}
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {tool === "task" ? (
          <div
            className="absolute left-16 top-1/2 z-10 w-[240px] -translate-y-1/2 rounded-[12px] border border-border/70 bg-card/95 p-2 shadow-xl shadow-black/40 backdrop-blur"
            onPointerDown={(event) => event.stopPropagation()}
          >
            <p className="px-1.5 pb-1.5 text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              Taruh task di canvas
            </p>
            <div className="max-h-[280px] overflow-y-auto">
              {pickableTasks.length === 0 ? (
                <p className="px-1.5 py-2 text-[11px] text-muted-foreground/70">
                  Tidak ada task aktif yang belum ditaruh.
                </p>
              ) : (
                pickableTasks.map((task) => (
                  <button
                    key={task.id}
                    type="button"
                    className="flex w-full items-start gap-2 rounded-[8px] px-1.5 py-1.5 text-left text-[11.5px] transition-colors hover:bg-secondary/70"
                    onClick={() => addTaskCard(task)}
                  >
                    <span
                      className={cn(
                        "mt-0.5 rounded px-1 py-px text-[8.5px] font-bold uppercase",
                        PRIORITY_PILL[task.priority] ??
                          "bg-secondary text-muted-foreground",
                      )}
                    >
                      {task.priority}
                    </span>
                    <span className="min-w-0 flex-1 truncate">
                      {task.title}
                    </span>
                  </button>
                ))
              )}
            </div>
          </div>
        ) : null}

        <div
          className="absolute left-0 top-0"
          style={{
            transform: `translate(${camera.x}px, ${camera.y}px) scale(${camera.zoom})`,
            transformOrigin: "0 0",
          }}
        >
          <svg
            className="pointer-events-none absolute left-0 top-0 overflow-visible"
            width="1"
            height="1"
            role="img"
          >
            <title>Konektor antar item canvas</title>
            {connectors.map((connector) => {
              const path = connectorPath(connector);
              if (!path) return null;
              const isSelected = selectedId === connector.id;
              return (
                <g key={connector.id}>
                  <path
                    d={path}
                    fill="none"
                    strokeWidth={isSelected ? 3 : 2}
                    strokeDasharray="7 5"
                    className={cn(
                      "pointer-events-auto cursor-pointer transition-colors",
                      isSelected
                        ? "stroke-amber-300"
                        : "stroke-amber-400/70 hover:stroke-amber-300",
                    )}
                    onPointerDown={(event) => {
                      event.stopPropagation();
                      setSelectedId(connector.id);
                    }}
                  />
                </g>
              );
            })}
            {penPoints && penPoints.length > 1 ? (
              <polyline
                points={penPoints.map((pt) => pt.join(",")).join(" ")}
                fill="none"
                stroke="#fbbf24"
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            ) : null}
          </svg>

          {nodes.map((item) => {
            const pos = posOf(item);
            const isSelected = selectedId === item.id;
            const isLinkSource = linkFromId === item.id;
            const isEditing = editingId === item.id;
            const colors = STICKY_COLORS[item.color] ?? STICKY_COLORS.amber;
            const rotation =
              item.kind === "sticky"
                ? item.id % 2 === 0
                  ? "-2deg"
                  : "1.5deg"
                : "0deg";
            const linkedTask =
              item.kind === "task"
                ? taskById.get(Number(item.text))
                : undefined;
            return (
              // biome-ignore lint/a11y/noStaticElementInteractions: drag item canvas berbasis pointer events, pola yang sama dengan scrum.tsx
              <div
                key={item.id}
                data-canvas-item={item.id}
                className={cn(
                  "absolute flex flex-col",
                  item.kind !== "stroke" &&
                    item.kind !== "shape" &&
                    "shadow-lg shadow-black/40",
                  item.kind === "stroke" && "pointer-events-none",
                  item.kind === "sticky" &&
                    cn("rounded-[10px] border p-3", colors.bg, colors.border),
                  item.kind === "frame" &&
                    cn(
                      "rounded-[14px] border bg-card/95 p-4 backdrop-blur-sm",
                      colors.border,
                    ),
                  item.kind === "task" &&
                    "rounded-[10px] border border-border/70 bg-card/95 p-3 backdrop-blur-sm",
                  isSelected && "ring-2 ring-foreground/50",
                  isLinkSource && "ring-2 ring-amber-300",
                  tool === "select" &&
                    !isEditing &&
                    "cursor-grab active:cursor-grabbing",
                )}
                style={{
                  left: pos.x,
                  top: pos.y,
                  width: item.w,
                  minHeight:
                    item.kind === "frame" ? 110 : item.kind === "task" ? 0 : 84,
                  height:
                    item.kind === "stroke" || item.kind === "shape"
                      ? item.h
                      : undefined,
                  transform: `rotate(${rotation})`,
                }}
                onPointerDown={(event) => onItemPointerDown(event, item)}
                onPointerMove={onPointerMove}
                onPointerUp={onPointerUp}
                onDoubleClick={(event) => {
                  event.stopPropagation();
                  startEditing(item);
                }}
              >
                {item.kind === "stroke" ? (
                  (() => {
                    let points: Array<[number, number]> = [];
                    try {
                      points = JSON.parse(item.text);
                    } catch {
                      points = [];
                    }
                    const hex = STROKE_HEX[item.color] ?? STROKE_HEX.amber;
                    return (
                      <svg
                        className="h-full w-full overflow-visible"
                        role="img"
                        aria-label="Goresan pen"
                      >
                        <polyline
                          points={points.map((pt) => pt.join(",")).join(" ")}
                          fill="none"
                          stroke="transparent"
                          strokeWidth="14"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                          style={{ pointerEvents: "visibleStroke" }}
                        />
                        <polyline
                          points={points.map((pt) => pt.join(",")).join(" ")}
                          fill="none"
                          stroke={hex}
                          strokeWidth="2.5"
                          strokeLinecap="round"
                          strokeLinejoin="round"
                          style={{ pointerEvents: "none" }}
                        />
                      </svg>
                    );
                  })()
                ) : item.kind === "shape" ? (
                  (() => {
                    const hex = STROKE_HEX[item.color] ?? STROKE_HEX.amber;
                    const common = {
                      fill: `${hex}22`,
                      stroke: hex,
                      strokeWidth: 2,
                    } as const;
                    return (
                      <svg
                        className="h-full w-full overflow-visible"
                        role="img"
                        aria-label={`Shape ${item.text}`}
                      >
                        {item.text === "ellipse" ? (
                          <ellipse
                            cx={item.w / 2}
                            cy={item.h / 2}
                            rx={item.w / 2 - 2}
                            ry={item.h / 2 - 2}
                            {...common}
                          />
                        ) : item.text === "diamond" ? (
                          <polygon
                            points={`${item.w / 2},2 ${item.w - 2},${item.h / 2} ${item.w / 2},${item.h - 2} 2,${item.h / 2}`}
                            {...common}
                          />
                        ) : item.text === "arrow" ? (
                          <g {...common} strokeLinecap="round">
                            <line
                              x1="4"
                              y1={item.h / 2}
                              x2={item.w - 26}
                              y2={item.h / 2}
                            />
                            <polyline
                              points={`${item.w - 34},${item.h / 2 - 12} ${item.w - 4},${item.h / 2} ${item.w - 34},${item.h / 2 + 12}`}
                              fill="none"
                            />
                          </g>
                        ) : (
                          <rect
                            x="2"
                            y="2"
                            width={item.w - 4}
                            height={item.h - 4}
                            rx="8"
                            {...common}
                          />
                        )}
                      </svg>
                    );
                  })()
                ) : item.kind === "task" ? (
                  linkedTask ? (
                    <>
                      <div className="mb-1.5 flex items-center gap-1.5">
                        <span
                          className={cn(
                            "rounded px-1.5 py-px text-[9px] font-bold uppercase",
                            PRIORITY_PILL[linkedTask.priority] ??
                              "bg-secondary text-muted-foreground",
                          )}
                        >
                          {linkedTask.priority}
                        </span>
                        <span className="text-[9px] font-semibold uppercase tracking-wide text-muted-foreground">
                          {linkedTask.status.replace("_", " ")}
                        </span>
                      </div>
                      <p className="text-[12.5px] font-medium leading-snug text-foreground">
                        {linkedTask.title}
                      </p>
                      <p className="mt-1.5 text-[10px] text-muted-foreground/70">
                        diupdate {formatRelative(linkedTask.updatedAt)} · task #
                        {linkedTask.id}
                      </p>
                    </>
                  ) : (
                    <p className="text-[11.5px] italic text-muted-foreground">
                      Task tidak ditemukan — mungkin sudah dihapus.
                    </p>
                  )
                ) : isEditing ? (
                  <textarea
                    // biome-ignore lint/a11y/noAutofocus: editor inline canvas memang harus langsung fokus
                    autoFocus
                    value={editText}
                    onChange={(event) => {
                      setEditText(event.target.value);
                      if (editingRef.current)
                        editingRef.current.text = event.target.value;
                    }}
                    onBlur={commitEditing}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") {
                        event.stopPropagation();
                        commitEditing();
                      }
                    }}
                    onPointerDown={(event) => event.stopPropagation()}
                    placeholder="Tulis di sini…"
                    className={cn(
                      "min-h-[60px] w-full flex-1 resize-none rounded-md border p-2 text-[12px] leading-relaxed outline-none",
                      item.kind === "sticky"
                        ? "border-black/20 bg-white/40 text-[#1b1a28] placeholder:text-[#1b1a28]/50"
                        : "border-border/60 bg-background/70 text-foreground placeholder:text-muted-foreground/60",
                    )}
                  />
                ) : item.kind === "frame" && item.text ? (
                  <>
                    <p className="mb-1 text-[13px] font-bold text-foreground">
                      {item.text.split("\n")[0]}
                    </p>
                    {item.text.includes("\n") ? (
                      <p className="whitespace-pre-wrap text-[11.5px] leading-relaxed text-muted-foreground">
                        {item.text.split("\n").slice(1).join("\n")}
                      </p>
                    ) : null}
                  </>
                ) : (
                  <p
                    className={cn(
                      "whitespace-pre-wrap text-[12px] leading-relaxed",
                      item.kind === "sticky"
                        ? cn("font-medium", colors.text)
                        : item.text
                          ? "text-foreground/90"
                          : "",
                      !item.text &&
                        item.kind !== "sticky" &&
                        "italic text-muted-foreground/50",
                      !item.text && item.kind === "sticky" && "opacity-50",
                    )}
                  >
                    {item.text ||
                      (item.kind === "frame"
                        ? "Frame kosong — klik dua kali untuk menulis"
                        : "Sticky kosong — klik dua kali")}
                  </p>
                )}
              </div>
            );
          })}
        </div>

        {nodes.length === 0 && !itemsQuery.isLoading ? (
          <div className="pointer-events-none absolute inset-0 grid place-items-center">
            <div className="text-center">
              <p className="text-[13px] font-semibold text-muted-foreground">
                Canvas masih kosong
              </p>
              <p className="mt-1 text-[11px] text-muted-foreground/70">
                Tambah sticky, frame, atau task card dari toolbar kiri.
                Hubungkan dengan tool link.
              </p>
            </div>
          </div>
        ) : null}

        <div
          className="absolute bottom-3 right-3 z-10 flex items-center gap-1 rounded-[10px] border border-border/70 bg-card/90 px-1.5 py-1 backdrop-blur"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <Button
            variant="ghost"
            size="sm"
            className="h-7 w-7 px-0"
            onClick={() =>
              setCamera((current) => ({
                ...current,
                zoom: clampZoom(current.zoom - 0.15),
              }))
            }
          >
            <Minus className="size-3.5" />
          </Button>
          <span className="min-w-[42px] text-center text-[10.5px] font-semibold text-muted-foreground">
            {Math.round(camera.zoom * 100)}%
          </span>
          <Button
            variant="ghost"
            size="sm"
            className="h-7 w-7 px-0"
            onClick={() =>
              setCamera((current) => ({
                ...current,
                zoom: clampZoom(current.zoom + 0.15),
              }))
            }
          >
            <Plus className="size-3.5" />
          </Button>
          <span className="mx-0.5 h-4 w-px bg-border/70" />
          <Button
            variant="ghost"
            size="sm"
            className="h-7 px-2 text-[10.5px]"
            onClick={fitView}
          >
            <Maximize className="size-3.5" /> Fit
          </Button>
        </div>

        {tool === "link" ? (
          <div className="absolute bottom-3 left-1/2 z-10 -translate-x-1/2 rounded-full border border-amber-400/40 bg-amber-400/10 px-3 py-1 text-[10.5px] font-semibold text-amber-200">
            {linkFromId === null
              ? "Klik item pertama untuk memulai koneksi"
              : "Klik item kedua untuk menyelesaikan koneksi"}
          </div>
        ) : null}
      </div>
    </div>
  );
}
