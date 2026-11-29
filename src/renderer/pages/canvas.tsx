import {
  Frame,
  Link2,
  Loader2,
  Maximize,
  Minus,
  MousePointer2,
  Plus,
  StickyNote,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/renderer/components/ui/button";
import {
  useCanvasItems,
  useCreateCanvasItem,
  useDeleteCanvasItem,
  useUpdateCanvasItem,
} from "@/renderer/hooks/use-canvas";
import type { CanvasItem } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";

type Camera = { x: number; y: number; zoom: number };
type Tool = "select" | "link";

const STICKY_COLORS: Record<string, { bg: string; border: string }> = {
  amber: { bg: "bg-amber-400/15", border: "border-amber-400/60" },
  emerald: { bg: "bg-emerald-400/15", border: "border-emerald-400/60" },
  red: { bg: "bg-red-400/15", border: "border-red-400/60" },
  zinc: { bg: "bg-zinc-400/10", border: "border-zinc-400/50" },
};
const COLOR_ORDER = ["amber", "emerald", "red", "zinc"];

const ZOOM_MIN = 0.3;
const ZOOM_MAX = 2;

function clampZoom(zoom: number) {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom));
}

export function CanvasPage() {
  const itemsQuery = useCanvasItems();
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
  // Posisi sementara selama drag — commit ke backend terjadi saat pointer up.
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

  const posOf = useCallback(
    (item: CanvasItem) => dragOffsets[item.id] ?? { x: item.x, y: item.y },
    [dragOffsets],
  );

  const nodeById = useMemo(() => {
    const map = new Map<number, CanvasItem>();
    for (const node of nodes) map.set(node.id, node);
    return map;
  }, [nodes]);

  const centerWorld = useCallback(() => {
    const rect = viewportRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (rect.width / 2 - camera.x) / camera.zoom,
      y: (rect.height / 2 - camera.y) / camera.zoom,
    };
  }, [camera]);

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

  const commitItem = (
    item: CanvasItem,
    patch: Partial<{ x: number; y: number; text: string; color: string }>,
  ) => {
    // Setiap commit digabung di atas snapshot lokal terakhir — bukan di atas
    // data query yang bisa basi — sehingga dua commit berurutan (mis. blur
    // menyimpan teks lalu klik swatch menyimpan warna) tidak saling menimpa
    // meski refresh daftar belum tiba.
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

  const onItemPointerDown = (event: React.PointerEvent, item: CanvasItem) => {
    if (item.kind === "connector") return;
    event.stopPropagation();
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

  const onBackgroundPointerDown = (event: React.PointerEvent) => {
    if (editingId !== null) commitEditing();
    setSelectedId(null);
    if (tool === "link") setLinkFromId(null);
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
    if (item.kind === "connector") return;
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

  const connectorPath = (connector: CanvasItem) => {
    const from =
      connector.fromId != null ? nodeById.get(connector.fromId) : undefined;
    const to =
      connector.toId != null ? nodeById.get(connector.toId) : undefined;
    if (!from || !to) return null;
    const fp = posOf(from);
    const tp = posOf(to);
    const x1 = fp.x + from.w / 2;
    const y1 = fp.y + 50;
    const x2 = tp.x + to.w / 2;
    const y2 = tp.y + 50;
    const mx = (x1 + x2) / 2;
    return `M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`;
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <header className="flex items-end justify-between gap-3">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Whiteboard
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Canvas
          </h1>
        </div>
        <div className="flex items-center gap-1.5 rounded-[12px] border border-border/70 bg-card/80 p-1.5">
          <Button
            variant={tool === "select" ? "secondary" : "ghost"}
            size="sm"
            className="h-8 px-2.5 text-[10.5px]"
            onClick={() => {
              setTool("select");
              setLinkFromId(null);
            }}
          >
            <MousePointer2 className="size-3.5" /> Pilih
          </Button>
          <Button
            variant={tool === "link" ? "secondary" : "ghost"}
            size="sm"
            className="h-8 px-2.5 text-[10.5px]"
            onClick={() => setTool("link")}
          >
            <Link2 className="size-3.5" /> Hubungkan
          </Button>
          <span className="mx-0.5 h-5 w-px bg-border/70" />
          <Button
            variant="ghost"
            size="sm"
            className="h-8 px-2.5 text-[10.5px]"
            onClick={() => addNode("sticky")}
            disabled={createItem.isPending}
          >
            <StickyNote className="size-3.5" /> Sticky
          </Button>
          <Button
            variant="ghost"
            size="sm"
            className="h-8 px-2.5 text-[10.5px]"
            onClick={() => addNode("frame")}
            disabled={createItem.isPending}
          >
            <Frame className="size-3.5" /> Frame
          </Button>
          <span className="mx-0.5 h-5 w-px bg-border/70" />
          {selectedItem && selectedItem.kind !== "connector" ? (
            <div className="flex items-center gap-1 px-1">
              {COLOR_ORDER.map((color) => (
                <button
                  key={color}
                  type="button"
                  aria-label={`Warna ${color}`}
                  className={cn(
                    "size-4 rounded-full border",
                    color === "amber" && "border-amber-400/70 bg-amber-400/40",
                    color === "emerald" &&
                      "border-emerald-400/70 bg-emerald-400/40",
                    color === "red" && "border-red-400/70 bg-red-400/40",
                    color === "zinc" && "border-zinc-400/70 bg-zinc-400/40",
                    selectedItem.color === color && "ring-2 ring-foreground/60",
                  )}
                  onClick={() => commitItem(selectedItem, { color })}
                />
              ))}
            </div>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            className="h-8 px-2.5 text-[10.5px] text-destructive hover:text-destructive"
            disabled={selectedId === null || deleteItem.isPending}
            onClick={removeSelected}
          >
            <Trash2 className="size-3.5" />
          </Button>
        </div>
      </header>

      <div
        ref={viewportRef}
        className={cn(
          "relative min-h-0 flex-1 touch-none select-none overflow-hidden rounded-xl border border-border/70 bg-[#0d0d10]",
          tool === "link" ? "cursor-crosshair" : "cursor-default",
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
          </svg>

          {nodes.map((item) => {
            const pos = posOf(item);
            const isSelected = selectedId === item.id;
            const isLinkSource = linkFromId === item.id;
            const isEditing = editingId === item.id;
            const colors = STICKY_COLORS[item.color] ?? STICKY_COLORS.amber;
            return (
              // biome-ignore lint/a11y/noStaticElementInteractions: drag item canvas berbasis pointer events, pola yang sama dengan scrum.tsx
              <div
                key={item.id}
                className={cn(
                  "absolute flex flex-col rounded-[10px] border p-3 shadow-lg shadow-black/40 backdrop-blur-sm",
                  item.kind === "frame"
                    ? cn("bg-card/90", colors.border)
                    : cn(colors.bg, colors.border),
                  isSelected && "ring-2 ring-foreground/50",
                  isLinkSource && "ring-2 ring-amber-300",
                  tool === "select" &&
                    !isEditing &&
                    "cursor-grab active:cursor-grabbing",
                )}
                data-canvas-item={item.id}
                style={{
                  left: pos.x,
                  top: pos.y,
                  width: item.w,
                  minHeight: item.kind === "frame" ? 110 : 84,
                }}
                onPointerDown={(event) => onItemPointerDown(event, item)}
                onPointerMove={onPointerMove}
                onPointerUp={onPointerUp}
                onDoubleClick={(event) => {
                  event.stopPropagation();
                  startEditing(item);
                }}
              >
                {isEditing ? (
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
                    className="min-h-[60px] w-full flex-1 resize-none rounded-md border border-border/60 bg-background/70 p-2 text-[12px] leading-relaxed text-foreground outline-none placeholder:text-muted-foreground/60"
                  />
                ) : (
                  <p
                    className={cn(
                      "whitespace-pre-wrap text-[12px] leading-relaxed",
                      item.text
                        ? "text-foreground/90"
                        : "text-muted-foreground/50 italic",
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
                Tambah sticky atau frame dari toolbar, drag untuk mengatur,
                hubungkan dengan tool link.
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
          <div className="absolute left-1/2 top-3 z-10 -translate-x-1/2 rounded-full border border-amber-400/40 bg-amber-400/10 px-3 py-1 text-[10.5px] font-semibold text-amber-200">
            {linkFromId === null
              ? "Klik item pertama untuk memulai koneksi"
              : "Klik item kedua untuk menyelesaikan koneksi"}
          </div>
        ) : null}
      </div>
    </div>
  );
}
