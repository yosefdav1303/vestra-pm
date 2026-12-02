import { toPng, toSvg } from "html-to-image";
import {
  ArrowRight,
  CheckSquare,
  Circle,
  Diamond,
  Download,
  Eraser,
  Frame,
  Link2,
  Loader2,
  Maximize,
  Minus,
  MousePointer2,
  PenLine,
  Plus,
  Redo2,
  Square,
  StickyNote,
  Trash2,
  Type,
  Undo2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { CanvasSwitcher } from "@/renderer/components/app/canvas-switcher";
import {
  CanvasUiComponent,
  parseCanvasUi,
} from "@/renderer/components/app/canvas-ui-component";
import { Crumbs } from "@/renderer/components/app/topbar";
import { PRIORITY_CHIP } from "@/renderer/components/app/v2";
import {
  useCanvasItems,
  useCreateCanvasItem,
  useDeleteCanvasItem,
  useUpdateCanvasItem,
} from "@/renderer/hooks/use-canvas";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import type { CanvasItem, Task } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";
import { taskCode } from "@/renderer/pages/tasks";
import { useUiStore } from "@/renderer/stores/ui-store";

type Camera = { x: number; y: number; zoom: number };
type Tool = "select" | "link" | "task" | "pen" | "shape" | "eraser" | "text";
type ShapeKind = "rect" | "ellipse" | "diamond" | "arrow";

// Sticky pastel ala mockup v-edgeless: kertas terang dengan teks gelap.
const COLOR_ORDER = [
  "amber",
  "emerald",
  "red",
  "blue",
  "violet",
  "pink",
  "orange",
  "zinc",
];

const STROKE_HEX: Record<string, string> = {
  amber: "#fbbf24",
  emerald: "#34d399",
  red: "#f87171",
  blue: "#60a5fa",
  violet: "#a78bfa",
  pink: "#f472b6",
  orange: "#fb923c",
  zinc: "#d4d4d8",
};
const INK_KEY = "vestra.canvas.ink";

// Model sticky dan frame ikut di kolom warna sebagai "warna:model", supaya
// item lama (hanya "warna") tetap terbaca tanpa mengubah database.
const MODELS: Record<string, string[]> = {
  sticky: ["square", "round", "circle", "solid"],
  frame: ["line", "dashed", "filled"],
};
const MODEL_LABEL: Record<string, string> = {
  square: "Square",
  round: "Rounded",
  circle: "Circle",
  solid: "Solid",
  line: "Outline",
  dashed: "Dashed",
  filled: "Filled",
};
function hueOf(color: string) {
  return color.split(":")[0];
}
function modelOf(item: { kind: string; color: string }) {
  const options = MODELS[item.kind];
  if (!options) return "";
  const saved = item.color.split(":")[1] ?? "";
  return options.includes(saved) ? saved : options[0];
}
function withModel(kind: string, hue: string, model: string) {
  return MODELS[kind] && model && model !== MODELS[kind][0]
    ? `${hue}:${model}`
    : hue;
}
/** Jenis item yang bisa jadi ujung konektor. */
/** Bentuk menyimpan jenisnya di baris pertama `text`, labelnya di baris sesudahnya. */
const shapeKind = (item: CanvasItem) => item.text.split("\n")[0];
const shapeLabel = (item: CanvasItem) =>
  item.text.split("\n").slice(1).join("\n");
function uiShell(item: CanvasItem): boolean {
  if (item.kind !== "component") return false;
  const kind = parseCanvasUi(item.text)?.kind;
  return kind === "frame" || kind === "browser" || kind === "phone";
}

/** Penghubung berpanah diawali "→"; sisanya label di tengah garis. */
const ARROW = "→";

const LINKABLE = new Set([
  "sticky",
  "frame",
  "task",
  "shape",
  "text",
  "component",
]);
/** Jenis item yang warnanya bisa diganti. */
const COLORABLE = new Set([
  "sticky",
  "frame",
  "stroke",
  "shape",
  "text",
  "component",
]);

type ItemState = {
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
};
type UpdateEntry = { id: number; before: ItemState; after: ItemState };
type UndoEntry =
  | { type: "create"; id: number; item: CanvasItem }
  | { type: "update"; id: number; before: ItemState; after: ItemState }
  | { type: "batch"; updates: UpdateEntry[] }
  | { type: "delete"; item: CanvasItem; links: CanvasItem[] };

const ZOOM_MIN = 0.3;
const ZOOM_MAX = 2;

function clampZoom(zoom: number) {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom));
}

const SNAP_GRID = 8;
function snapValue(value: number, bypass: boolean) {
  return bypass ? value : Math.round(value / SNAP_GRID) * SNAP_GRID;
}

function smartSnapPosition(
  x: number,
  y: number,
  w: number,
  h: number,
  itemId: number,
  items: CanvasItem[],
  bypass: boolean,
) {
  const grid = {
    x: snapValue(x, bypass),
    y: snapValue(y, bypass),
  };
  if (bypass) return grid;
  const threshold = 6;
  let bestX: { delta: number; value: number } | null = null;
  let bestY: { delta: number; value: number } | null = null;
  for (const other of items) {
    if (
      other.id === itemId ||
      other.kind === "connector" ||
      other.kind === "stroke"
    )
      continue;
    const otherH =
      other.h ||
      (other.kind === "text" ? 36 : other.kind === "frame" ? 110 : 84);
    const xs = [other.x, other.x + other.w / 2, other.x + other.w];
    const ys = [other.y, other.y + otherH / 2, other.y + otherH];
    const ownXs = [grid.x, grid.x + w / 2, grid.x + w];
    const ownYs = [grid.y, grid.y + h / 2, grid.y + h];
    for (let ownIndex = 0; ownIndex < ownXs.length; ownIndex += 1) {
      for (const target of xs) {
        const delta = target - ownXs[ownIndex];
        if (
          Math.abs(delta) <= threshold &&
          (!bestX || Math.abs(delta) < Math.abs(bestX.delta))
        )
          bestX = { delta, value: target };
      }
      for (const target of ys) {
        const delta = target - ownYs[ownIndex];
        if (
          Math.abs(delta) <= threshold &&
          (!bestY || Math.abs(delta) < Math.abs(bestY.delta))
        )
          bestY = { delta, value: target };
      }
    }
  }
  return {
    x: Math.round(grid.x + (bestX?.delta ?? 0)),
    y: Math.round(grid.y + (bestY?.delta ?? 0)),
  };
}

const ACTIVE_CANVAS_KEY = "vestra.canvas.active";

const MIN_SIZE: Record<string, { w: number; h: number }> = {
  sticky: { w: 110, h: 84 },
  frame: { w: 160, h: 110 },
  task: { w: 150, h: 0 },
  text: { w: 80, h: 0 },
  shape: { w: 40, h: 30 },
  component: { w: 36, h: 24 },
};

export function CanvasPage() {
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const [canvasId, setCanvasId] = useState(() => {
    const saved = Number(localStorage.getItem(ACTIVE_CANVAS_KEY));
    return Number.isInteger(saved) && saved > 0 ? saved : 1;
  });
  const canvasIdRef = useRef(canvasId);
  canvasIdRef.current = canvasId;
  const selectCanvas = useCallback((id: number) => {
    if (id === canvasIdRef.current) return;
    commitEditingRef.current();
    localStorage.setItem(ACTIVE_CANVAS_KEY, String(id));
    setCanvasId(id);
    undoRef.current = [];
    setUndoCount(0);
    redoRef.current = [];
    setRedoCount(0);
    setSelectedId(null);
    setLinkFromId(null);
    setEditingId(null);
  }, []);
  const itemsQuery = useCanvasItems(canvasId);
  const tasksQuery = useTasks();
  const createItem = useCreateCanvasItem(canvasId);
  const updateItem = useUpdateCanvasItem();
  const deleteItem = useDeleteCanvasItem();

  const viewportRef = useRef<HTMLDivElement>(null);
  const [camera, setCamera] = useState<Camera>({ x: 80, y: 60, zoom: 1 });
  const [tool, setTool] = useState<Tool>("select");
  // Warna untuk goresan pensil, bentuk, sticky, dan teks berikutnya.
  const [ink, setInkState] = useState(() => {
    const saved = localStorage.getItem(INK_KEY) ?? "";
    return COLOR_ORDER.includes(saved) ? saved : "amber";
  });
  const setInk = (color: string) => {
    localStorage.setItem(INK_KEY, color);
    setInkState(color);
  };
  const cameraRef = useRef<Camera>({ x: 80, y: 60, zoom: 1 });
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [linkFromId, setLinkFromId] = useState<number | null>(null);
  // Garis sementara saat menarik dari titik sambung item terpilih.
  const [linkDrag, setLinkDrag] = useState<{
    fromId: number;
    x: number;
    y: number;
  } | null>(null);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const editingRef = useRef<{ id: number; text: string } | null>(null);
  const commitEditingRef = useRef<() => void>(() => {});
  const pendingItemsRef = useRef(new Map<number, CanvasItem>());
  const [penPoints, setPenPoints] = useState<Array<[number, number]> | null>(
    null,
  );
  const penRef = useRef<Array<[number, number]> | null>(null);
  const erasingRef = useRef(false);
  const erasedRef = useRef<Set<number>>(new Set());
  const [dragOffsets, setDragOffsets] = useState<
    Record<number, { x: number; y: number }>
  >({});
  const [sizeOffsets, setSizeOffsets] = useState<
    Record<number, { w: number; h: number }>
  >({});
  const dragRef = useRef<{
    kind: "pan" | "item" | "resize";
    pointerId: number;
    startX: number;
    startY: number;
    originX: number;
    originY: number;
    originW?: number;
    originH?: number;
    itemId?: number;
    item?: CanvasItem;
    children?: Array<{ id: number; x: number; y: number; item: CanvasItem }>;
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
  const itemsRef = useRef(items);
  itemsRef.current = items;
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

  const posOf = useCallback(
    (item: CanvasItem) => dragOffsets[item.id] ?? { x: item.x, y: item.y },
    [dragOffsets],
  );

  const nodeById = useMemo(() => {
    const map = new Map<number, CanvasItem>();
    for (const node of nodes) map.set(node.id, node);
    return map;
  }, [nodes]);

  cameraRef.current = camera;
  // Scroll mouse memperbesar/memperkecil tepat di posisi kursor. Listener
  // dipasang manual karena React mendaftarkan wheel sebagai passive.
  useEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = viewport.getBoundingClientRect();
      const px = event.clientX - rect.left;
      const py = event.clientY - rect.top;
      const current = cameraRef.current;
      const zoom = clampZoom(current.zoom * Math.exp(-event.deltaY * 0.0015));
      const ratio = zoom / current.zoom;
      setCamera({
        zoom,
        x: px - (px - current.x) * ratio,
        y: py - (py - current.y) * ratio,
      });
    };
    viewport.addEventListener("wheel", onWheel, { passive: false });
    return () => viewport.removeEventListener("wheel", onWheel);
  }, []);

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
    addItem({
      kind,
      x: Math.round(center.x - (kind === "frame" ? 140 : 85)),
      y: Math.round(center.y - 60),
      w: kind === "frame" ? 280 : 170,
      h: 0,
      text: "",
      color: kind === "frame" ? "zinc" : ink,
      fromId: null,
      toId: null,
    });
  };

  const addTaskCard = (task: Task) => {
    const center = centerWorld();
    addItem({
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
    addItem({
      kind: "shape",
      x: Math.round(center.x - 80),
      y: Math.round(center.y - 50),
      w: shape === "arrow" ? 160 : 140,
      h: shape === "arrow" ? 60 : 100,
      text: shape,
      color: ink,
      fromId: null,
      toId: null,
    });
    setTool("select");
  };

  // ── Undo ──────────────────────────────────────────────────────────────
  const undoRef = useRef<UndoEntry[]>([]);
  const redoRef = useRef<UndoEntry[]>([]);
  const [undoCount, setUndoCount] = useState(0);
  const [redoCount, setRedoCount] = useState(0);
  const pushUndo = (entry: UndoEntry, keepRedo = false) => {
    undoRef.current = [...undoRef.current.slice(-99), entry];
    setUndoCount(undoRef.current.length);
    if (!keepRedo) {
      redoRef.current = [];
      setRedoCount(0);
    }
  };
  const pushRedo = (entry: UndoEntry) => {
    redoRef.current = [...redoRef.current.slice(-99), entry];
    setRedoCount(redoRef.current.length);
  };
  const canvasInput = (source: CanvasItem) => ({
    kind: source.kind,
    x: source.x,
    y: source.y,
    w: source.w,
    h: source.h,
    text: source.text,
    color: source.color,
    fromId: source.fromId,
    toId: source.toId,
  });
  const fixItemId = (
    source: CanvasItem,
    from: number,
    to: number,
  ): CanvasItem => ({
    ...source,
    id: source.id === from ? to : source.id,
    fromId: source.fromId === from ? to : source.fromId,
    toId: source.toId === from ? to : source.toId,
  });
  const remapEntry = (
    entry: UndoEntry,
    from: number,
    to: number,
  ): UndoEntry => {
    if (entry.type === "delete")
      return {
        ...entry,
        item: fixItemId(entry.item, from, to),
        links: entry.links.map((link) => fixItemId(link, from, to)),
      };
    if (entry.type === "create")
      return {
        ...entry,
        id: entry.id === from ? to : entry.id,
        item: fixItemId(entry.item, from, to),
      };
    if (entry.type === "batch")
      return {
        ...entry,
        updates: entry.updates.map((update) => ({
          ...update,
          id: update.id === from ? to : update.id,
        })),
      };
    return { ...entry, id: entry.id === from ? to : entry.id };
  };
  const remapIds = (from: number, to: number) => {
    undoRef.current = undoRef.current.map((entry) =>
      remapEntry(entry, from, to),
    );
    redoRef.current = redoRef.current.map((entry) =>
      remapEntry(entry, from, to),
    );
  };

  const addItem = (
    input: Parameters<typeof createItem.mutate>[0],
    options?: { onSuccess?: (item: CanvasItem) => void },
  ) => {
    const owner = canvasIdRef.current;
    createItem.mutate(input, {
      onSuccess: (item) => {
        // Canvas sudah diganti sebelum item selesai dibuat: jangan masuk ke
        // riwayat undo canvas yang lain.
        if (owner !== canvasIdRef.current) return;
        pendingItemsRef.current.set(item.id, item);
        pushUndo({ type: "create", id: item.id, item });
        options?.onSuccess?.(item);
      },
    });
  };

  const removeItem = (id: number) => {
    const item = itemsRef.current.find((entry) => entry.id === id);
    const last = undoRef.current[undoRef.current.length - 1];
    const text = latestRef.current[id]?.text ?? item?.text ?? "";
    if (last?.type === "create" && last.id === id && text === "") {
      // Item baru yang masih kosong lalu dibuang: tidak ada yang perlu
      // dipulihkan, langkah pembuatannya ikut dihapus dari riwayat.
      undoRef.current = undoRef.current.slice(0, -1);
      setUndoCount(undoRef.current.length);
    } else if (item) {
      pushUndo({
        type: "delete",
        item,
        // Menghapus item ikut menghapus garis penghubungnya.
        links: itemsRef.current.filter(
          (entry) =>
            entry.kind === "connector" &&
            (entry.fromId === id || entry.toId === id),
        ),
      });
    }
    delete latestRef.current[id];
    deleteItem.mutate(id);
  };

  const undo = () => {
    const entry = undoRef.current[undoRef.current.length - 1];
    if (!entry) return;
    undoRef.current = undoRef.current.slice(0, -1);
    setUndoCount(undoRef.current.length);
    pushRedo(entry);
    setSelectedId(null);
    if (entry.type === "create") {
      delete latestRef.current[entry.id];
      deleteItem.mutate(entry.id);
      return;
    }
    if (entry.type === "update") {
      latestRef.current[entry.id] = entry.before;
      updateItem.mutate({ id: entry.id, input: entry.before });
      return;
    }
    if (entry.type === "batch") {
      for (const update of [...entry.updates].reverse()) {
        latestRef.current[update.id] = update.before;
        updateItem.mutate({ id: update.id, input: update.before });
      }
      return;
    }
    const owner = canvasIdRef.current;
    // Item yang dipulihkan mendapat id baru: semua langkah undo/redo yang
    // lebih lama (termasuk garis penghubung yang ikut terhapus) diarahkan ke id itu.
    const swapId = (from: number, to: number) => {
      remapIds(from, to);
      return (source: CanvasItem) => fixItemId(source, from, to);
    };
    createItem.mutate(canvasInput(entry.item), {
      onSuccess: (restored) => {
        if (owner !== canvasIdRef.current) return;
        const fix = swapId(entry.item.id, restored.id);
        for (const link of entry.links)
          createItem.mutate(canvasInput(fix(link)), {
            onSuccess: (line) => {
              if (owner === canvasIdRef.current) swapId(link.id, line.id);
            },
          });
      },
    });
  };

  const redo = () => {
    const entry = redoRef.current[redoRef.current.length - 1];
    if (!entry) return;
    redoRef.current = redoRef.current.slice(0, -1);
    setRedoCount(redoRef.current.length);
    setSelectedId(null);
    if (entry.type === "create") {
      const owner = canvasIdRef.current;
      createItem.mutate(canvasInput(entry.item), {
        onSuccess: (item) => {
          if (owner !== canvasIdRef.current) return;
          remapIds(entry.item.id, item.id);
          pushUndo({ type: "create", id: item.id, item }, true);
        },
      });
      return;
    }
    if (entry.type === "update") {
      latestRef.current[entry.id] = entry.after;
      updateItem.mutate({ id: entry.id, input: entry.after });
      pushUndo(entry, true);
      return;
    }
    if (entry.type === "batch") {
      for (const update of entry.updates) {
        latestRef.current[update.id] = update.after;
        updateItem.mutate({ id: update.id, input: update.after });
      }
      pushUndo(entry, true);
      return;
    }
    // Menghapus endpoint ikut cascade konektornya di SQLite, jadi redo delete
    // cukup menghapus item utama lalu menyimpan kembali snapshot undo-nya.
    delete latestRef.current[entry.item.id];
    deleteItem.mutate(entry.item.id);
    pushUndo(entry, true);
  };

  const commitMany = (
    changes: Array<{
      item: CanvasItem;
      patch: Partial<{
        x: number;
        y: number;
        w: number;
        h: number;
        text: string;
        color: string;
      }>;
    }>,
  ) => {
    const updates: UpdateEntry[] = [];
    for (const { item, patch } of changes) {
      const base = latestRef.current[item.id] ?? {
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        text: item.text,
        color: item.color,
      };
      const merged = { ...base, ...patch };
      if (
        merged.x === base.x &&
        merged.y === base.y &&
        merged.w === base.w &&
        merged.h === base.h &&
        merged.text === base.text &&
        merged.color === base.color
      )
        continue;
      latestRef.current[item.id] = merged;
      updates.push({ id: item.id, before: base, after: merged });
    }
    if (updates.length === 0) return;
    if (updates.length === 1) {
      const update = updates[0];
      const last = undoRef.current[undoRef.current.length - 1];
      const firstText =
        last?.type === "create" &&
        last.id === update.id &&
        update.before.text === "" &&
        update.before.x === update.after.x &&
        update.before.y === update.after.y &&
        update.before.w === update.after.w &&
        update.before.h === update.after.h &&
        update.before.color === update.after.color;
      if (firstText) {
        // Teks pertama tetap satu langkah dengan pembuatan item. Snapshot create
        // ikut membawa teks itu agar redo tidak memulihkan item kosong.
        undoRef.current = undoRef.current.map((entry, index) =>
          index === undoRef.current.length - 1 && entry.type === "create"
            ? { ...entry, item: { ...entry.item, text: update.after.text } }
            : entry,
        );
      } else {
        pushUndo({
          type: "update",
          id: update.id,
          before: update.before,
          after: update.after,
        });
      }
    } else {
      pushUndo({ type: "batch", updates });
    }
    for (const update of updates)
      updateItem.mutate({ id: update.id, input: update.after });
  };

  const commitItem = (
    item: CanvasItem,
    patch: Partial<{
      x: number;
      y: number;
      w: number;
      h: number;
      text: string;
      color: string;
    }>,
  ) => commitMany([{ item, patch }]);

  /** Menyusun ulang diagram berlapis kiri→kanan mengikuti konektor. */
  const autoLayout = () => {
    const frames = nodes.filter((item) => item.kind === "frame");
    const insideFrame = (item: CanvasItem) =>
      frames.some((frame) => {
        const centerX = item.x + item.w / 2;
        const centerY = item.y + heightOf(item) / 2;
        return (
          centerX >= frame.x &&
          centerX <= frame.x + frame.w &&
          centerY >= frame.y &&
          centerY <= frame.y + heightOf(frame)
        );
      });
    // Layout campuran frame + kartu bebas belum aman: kartu bebas bisa
    // menumpuk frame dan link yang melewati grup kehilangan konteksnya.
    // Jangan ubah apa pun sampai layout grup sebagai satu unit tersedia.
    const freeNodes = nodes.filter((item) => item.kind !== "frame");
    if (freeNodes.some(insideFrame)) {
      toast.message(t("Auto layout is not available for framed groups yet"));
      return;
    }
    const movable = freeNodes;
    if (movable.length < 2) return;
    const known = new Set(movable.map((item) => item.id));
    const edges = connectors
      .filter(
        (item) =>
          item.fromId != null &&
          item.toId != null &&
          known.has(item.fromId) &&
          known.has(item.toId) &&
          item.fromId !== item.toId,
      )
      .map((item) => ({
        from: item.fromId as number,
        to: item.toId as number,
      }));
    const outgoing = new Map<number, number[]>();
    for (const edge of edges)
      outgoing.set(edge.from, [...(outgoing.get(edge.from) ?? []), edge.to]);

    // Hanya edge maju yang menentukan layer; edge balik pada cycle tetap
    // digambar, tetapi tidak membuat perhitungan layer berputar tanpa akhir.
    const state = new Map<number, "open" | "done">();
    const forward: Array<{ from: number; to: number }> = [];
    const visit = (start: number) => {
      const stack = [{ id: start, at: 0 }];
      state.set(start, "open");
      while (stack.length > 0) {
        const top = stack[stack.length - 1];
        const to = (outgoing.get(top.id) ?? [])[top.at];
        if (to === undefined) {
          state.set(top.id, "done");
          stack.pop();
          continue;
        }
        top.at += 1;
        if (state.get(to) === "open") continue;
        forward.push({ from: top.id, to });
        if (!state.has(to)) {
          state.set(to, "open");
          stack.push({ id: to, at: 0 });
        }
      }
    };
    for (const item of movable) if (!state.has(item.id)) visit(item.id);

    const depth = new Map(movable.map((item) => [item.id, 0]));
    for (let pass = 0; pass < movable.length; pass += 1) {
      let moved = false;
      for (const edge of forward) {
        const next = (depth.get(edge.from) ?? 0) + 1;
        if ((depth.get(edge.to) ?? 0) < next) {
          depth.set(edge.to, next);
          moved = true;
        }
      }
      if (!moved) break;
    }

    const columns = new Map<number, CanvasItem[]>();
    for (const item of movable) {
      const at = depth.get(item.id) ?? 0;
      columns.set(at, [...(columns.get(at) ?? []), item]);
    }
    const ordered = [...columns.entries()].sort((a, b) => a[0] - b[0]);
    const gapX = 84;
    const gapY = 30;
    const metrics = ordered.map(([, column]) => {
      const sorted = [...column].sort((a, b) => a.y - b.y || a.x - b.x);
      return {
        column: sorted,
        width: Math.max(...sorted.map((item) => item.w)),
        height:
          sorted.reduce((sum, item) => sum + heightOf(item), 0) +
          Math.max(0, sorted.length - 1) * gapY,
      };
    });
    const totalHeight = Math.max(...metrics.map((item) => item.height));
    const originX = Math.min(...movable.map((item) => item.x));
    const originY = Math.min(...movable.map((item) => item.y));
    const changes: Array<{
      item: CanvasItem;
      patch: { x: number; y: number };
    }> = [];
    let x = originX;
    for (const metric of metrics) {
      let y = originY + (totalHeight - metric.height) / 2;
      for (const item of metric.column) {
        changes.push({
          item,
          patch: {
            x: Math.round(x + (metric.width - item.w) / 2),
            y: Math.round(y),
          },
        });
        y += heightOf(item) + gapY;
      }
      x += metric.width + gapX;
    }
    commitMany(changes);
    if (changes.length > 0) toast.success(t("Canvas layout tidied"));
  };

  // Hapus item di titik pointer — dipakai saat klik maupun drag erase.
  const eraseAt = (clientX: number, clientY: number) => {
    const hit = document.elementFromPoint(clientX, clientY);
    const host = hit?.closest("[data-canvas-item]");
    if (!host) return;
    const id = Number(host.getAttribute("data-canvas-item"));
    if (!id || erasedRef.current.has(id)) return;
    erasedRef.current.add(id);
    removeItem(id);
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
        addItem({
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
    const frameWidth = sizeOffsets[item.id]?.w ?? item.w;
    const frameHeight = sizeOffsets[item.id]?.h ?? heightOf(item);
    const children =
      item.kind === "frame" || uiShell(item)
        ? nodes
            .filter((other) => {
              if (other.id === item.id || other.kind === "connector")
                return false;
              const at = posOf(other);
              const width = sizeOffsets[other.id]?.w ?? other.w;
              const height = sizeOffsets[other.id]?.h ?? heightOf(other);
              const centerX = at.x + width / 2;
              const centerY = at.y + height / 2;
              return (
                centerX >= start.x &&
                centerX <= start.x + frameWidth &&
                centerY >= start.y &&
                centerY <= start.y + frameHeight
              );
            })
            .map((other) => {
              const at = posOf(other);
              return { id: other.id, x: at.x, y: at.y, item: other };
            })
        : [];
    dragRef.current = {
      kind: "item",
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: start.x,
      originY: start.y,
      itemId: item.id,
      item,
      children,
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
    if (tool === "text") {
      const rect = viewportRef.current?.getBoundingClientRect();
      if (!rect || event.button !== 0) return;
      // Teks dibuat di titik klik dan langsung bisa diketik.
      addItem(
        {
          kind: "text",
          x: Math.round((event.clientX - rect.left - camera.x) / camera.zoom),
          y: Math.round(
            (event.clientY - rect.top - camera.y) / camera.zoom - 16,
          ),
          w: 260,
          h: 0,
          text: "",
          color: ink,
          fromId: null,
          toId: null,
        },
        {
          onSuccess: (item) => {
            editingRef.current = { id: item.id, text: "" };
            setEditingId(item.id);
            setEditText("");
            setSelectedId(item.id);
          },
        },
      );
      setTool("select");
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

  // Pegangan di sudut kanan-bawah item terpilih: seret untuk ubah ukuran.
  const onResizePointerDown = (event: React.PointerEvent, item: CanvasItem) => {
    event.stopPropagation();
    if (event.button !== 0) return;
    const el = viewportRef.current?.querySelector<HTMLElement>(
      `[data-canvas-item="${item.id}"]`,
    );
    dragRef.current = {
      kind: "resize",
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: item.x,
      originY: item.y,
      originW: item.w,
      // Item lama menyimpan h = 0 (tinggi mengikuti isi): mulai dari tinggi
      // yang sedang tampil.
      originH: item.kind === "shape" ? item.h : (el?.offsetHeight ?? item.h),
      itemId: item.id,
      item,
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
    } else if (drag.kind === "resize" && drag.itemId != null) {
      const min = MIN_SIZE[drag.item?.kind ?? ""] ?? MIN_SIZE.sticky;
      setSizeOffsets((current) => ({
        ...current,
        [drag.itemId as number]: {
          w: snapValue(
            Math.max(min.w, (drag.originW ?? 0) + dx / camera.zoom),
            event.altKey,
          ),
          h: snapValue(
            Math.max(min.h, (drag.originH ?? 0) + dy / camera.zoom),
            event.altKey,
          ),
        },
      }));
    } else if (drag.itemId != null) {
      const item = drag.item;
      const width = item?.w ?? 100;
      const height =
        (item ? sizeOffsets[item.id]?.h : 0) ||
        item?.h ||
        (item?.kind === "text" ? 36 : item?.kind === "frame" ? 110 : 84);
      const snapped = smartSnapPosition(
        drag.originX + dx / camera.zoom,
        drag.originY + dy / camera.zoom,
        width,
        height,
        drag.itemId as number,
        itemsRef.current,
        event.altKey,
      );
      const deltaX = snapped.x - drag.originX;
      const deltaY = snapped.y - drag.originY;
      setDragOffsets((current) => {
        const next = {
          ...current,
          [drag.itemId as number]: snapped,
        };
        for (const child of drag.children ?? []) {
          next[child.id] = {
            x: Math.round(child.x + deltaX),
            y: Math.round(child.y + deltaY),
          };
        }
        return next;
      });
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
        addItem({
          kind: "stroke",
          x: Math.round(minX - pad),
          y: Math.round(minY - pad),
          w: Math.round(Math.max(...xs) - minX + pad * 2),
          h: Math.round(Math.max(...ys) - minY + pad * 2),
          text: JSON.stringify(
            points.map((p) => [p[0] - minX + pad, p[1] - minY + pad]),
          ),
          color: ink,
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
      const item = drag.item;
      const width = item.w;
      const height =
        sizeOffsets[item.id]?.h ??
        item.h ??
        (item.kind === "text" ? 36 : item.kind === "frame" ? 110 : 84);
      const snapped = smartSnapPosition(
        drag.originX + (event.clientX - drag.startX) / camera.zoom,
        drag.originY + (event.clientY - drag.startY) / camera.zoom,
        width,
        height,
        drag.itemId,
        itemsRef.current,
        event.altKey,
      );
      const offset = dragOffsets[drag.itemId] ?? snapped;
      if (offset) {
        const x = Math.round(offset.x);
        const y = Math.round(offset.y);
        const children = drag.children ?? [];
        if (children.length > 0) {
          const deltaX = x - drag.originX;
          const deltaY = y - drag.originY;
          commitMany([
            { item: drag.item, patch: { x, y } },
            ...children.map((child) => ({
              item: child.item,
              patch: {
                x: Math.round(child.x + deltaX),
                y: Math.round(child.y + deltaY),
              },
            })),
          ]);
        } else {
          commitItem(drag.item, { x, y });
        }
      }
    }
    if (drag.kind === "resize" && drag.itemId != null) {
      // Dihitung dari posisi lepas, bukan state: gerakan terakhir bisa belum
      // sempat dirender saat tombol dilepas.
      const min = MIN_SIZE[drag.item?.kind ?? ""] ?? MIN_SIZE.sticky;
      const size = {
        w: snapValue(
          Math.max(
            min.w,
            (drag.originW ?? 0) + (event.clientX - drag.startX) / camera.zoom,
          ),
          event.altKey,
        ),
        h: snapValue(
          Math.max(
            min.h,
            (drag.originH ?? 0) + (event.clientY - drag.startY) / camera.zoom,
          ),
          event.altKey,
        ),
      };
      if (drag.item && drag.moved) {
        // Seret melebar saja tidak mengunci tinggi yang mengikuti isi.
        const tall = Math.round(size.h) !== Math.round(drag.originH ?? 0);
        commitItem(drag.item, {
          w: Math.round(size.w),
          ...(tall ? { h: Math.round(size.h) } : {}),
        });
      }
      setSizeOffsets((current) => {
        const next = { ...current };
        delete next[drag.itemId as number];
        return next;
      });
    }
    if (drag.kind === "item" && drag.itemId != null) {
      setDragOffsets((current) => {
        const next = { ...current };
        delete next[drag.itemId as number];
        for (const child of drag.children ?? []) delete next[child.id];
        return next;
      });
    }
  };

  const startEditing = (item: CanvasItem) => {
    if (
      item.kind !== "sticky" &&
      item.kind !== "frame" &&
      item.kind !== "text" &&
      item.kind !== "shape" &&
      item.kind !== "component"
    )
      return;
    const text =
      item.kind === "shape"
        ? shapeLabel(item)
        : item.kind === "component"
          ? (parseCanvasUi(item.text)?.label ?? "")
          : item.text;
    editingRef.current = { id: item.id, text };
    setEditingId(item.id);
    setEditText(text);
  };

  const commitEditing = () => {
    const editing = editingRef.current;
    editingRef.current = null;
    setEditingId(null);
    if (!editing) return;
    const item =
      nodeById.get(editing.id) ?? pendingItemsRef.current.get(editing.id);
    // Teks yang dibiarkan kosong tidak meninggalkan item tak terlihat.
    if (item?.kind === "text" && !editing.text.trim()) {
      removeItem(item.id);
      setSelectedId(null);
      return;
    }
    if (item?.kind === "shape") {
      const label = editing.text.trim();
      const text = label ? `${shapeKind(item)}\n${label}` : shapeKind(item);
      if (text !== item.text) commitItem(item, { text });
      return;
    }
    if (item?.kind === "component") {
      const payload = parseCanvasUi(item.text);
      if (payload) {
        const text = JSON.stringify({ ...payload, label: editing.text.trim() });
        if (text !== item.text) commitItem(item, { text });
      }
      return;
    }
    if (item && editing.text !== item.text) {
      commitItem(item, { text: editing.text });
    }
  };

  commitEditingRef.current = commitEditing;

  const removeSelected = () => {
    if (selectedId === null) return;
    removeItem(selectedId);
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

  const exportCanvas = async (format: "png" | "svg") => {
    const node = viewportRef.current;
    if (!node) return;
    try {
      const render = format === "png" ? toPng : toSvg;
      const dataUrl = await render(node, {
        backgroundColor: "#111111",
        pixelRatio: format === "png" ? 2 : 1,
        filter: (element) =>
          !(
            element instanceof HTMLElement &&
            element.closest(".pop,.cv-hint") !== null
          ),
      });
      const link = document.createElement("a");
      link.download = `vestra-canvas-${new Date().toISOString().slice(0, 10)}.${format}`;
      link.href = dataUrl;
      link.click();
      toast.success(t("Canvas exported as {0}", format.toUpperCase()));
    } catch (error) {
      toast.error(
        error instanceof Error ? error.message : t("The canvas export failed."),
      );
    }
  };

  const undoLatest = useRef(undo);
  undoLatest.current = undo;
  const redoLatest = useRef(redo);
  redoLatest.current = redo;
  const removeLatest = useRef(removeItem);
  removeLatest.current = removeItem;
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
        removeLatest.current(selectedId);
        setSelectedId(null);
      }
      if (event.key === "Escape") {
        setSelectedId(null);
        setLinkFromId(null);
        setTool("select");
      }
      if (
        (event.ctrlKey || event.metaKey) &&
        ((event.shiftKey && event.key.toLowerCase() === "z") ||
          event.key.toLowerCase() === "y")
      ) {
        const target = event.target as HTMLElement | null;
        if (
          target &&
          (target.tagName === "INPUT" || target.tagName === "TEXTAREA")
        )
          return;
        event.preventDefault();
        redoLatest.current();
        return;
      }
      if (
        (event.ctrlKey || event.metaKey) &&
        !event.shiftKey &&
        event.key.toLowerCase() === "z"
      ) {
        const target = event.target as HTMLElement | null;
        if (
          target &&
          (target.tagName === "INPUT" || target.tagName === "TEXTAREA")
        )
          return;
        event.preventDefault();
        undoLatest.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedId, editingId]);

  const onPortPointerDown = (event: React.PointerEvent, item: CanvasItem) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    const toWorld = (clientX: number, clientY: number) => {
      const rect = viewportRef.current?.getBoundingClientRect();
      const view = cameraRef.current;
      return {
        x: (clientX - (rect?.left ?? 0) - view.x) / view.zoom,
        y: (clientY - (rect?.top ?? 0) - view.y) / view.zoom,
      };
    };
    setLinkDrag({ fromId: item.id, ...toWorld(event.clientX, event.clientY) });
    const move = (ev: PointerEvent) =>
      setLinkDrag({ fromId: item.id, ...toWorld(ev.clientX, ev.clientY) });
    const stop = (ev: PointerEvent | KeyboardEvent) => {
      if (ev instanceof KeyboardEvent && ev.key !== "Escape") return;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
      window.removeEventListener("keydown", stop, true);
      setLinkDrag(null);
      if (!(ev instanceof PointerEvent) || ev.type !== "pointerup") return;
      // Hanya benda teratas di bawah kursor; lapisan garis SVG dilewati.
      const top = document
        .elementsFromPoint(ev.clientX, ev.clientY)
        .find((el) => !(el instanceof SVGElement));
      const hit = top?.closest<HTMLElement>("[data-canvas-item]");
      const target = hit ? nodeById.get(Number(hit.dataset.canvasItem)) : null;
      if (!target || target.id === item.id || !LINKABLE.has(target.kind))
        return;
      const exists = connectors.some(
        (link) =>
          (link.fromId === item.id && link.toId === target.id) ||
          (link.fromId === target.id && link.toId === item.id),
      );
      if (exists) return;
      addItem({
        kind: "connector",
        x: 0,
        y: 0,
        w: 0,
        h: 0,
        text: "",
        color: "amber",
        fromId: item.id,
        toId: target.id,
      });
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", stop, true);
  };

  const selectedItem =
    selectedId !== null
      ? (nodeById.get(selectedId) ??
        connectors.find((c) => c.id === selectedId) ??
        null)
      : null;

  // Tinggi render aktual item (fallback estimasi per kind bila belum ter-render).
  const heightOf = (item: CanvasItem) => {
    // Stroke/shape punya geometri eksplisit. Wrapper DOM menambah area handle
    // di bawah tinta, sehingga tidak boleh dipakai untuk hit-test grouping.
    if (
      item.kind === "stroke" ||
      item.kind === "shape" ||
      item.kind === "component"
    )
      return item.h;
    const el = viewportRef.current?.querySelector<HTMLElement>(
      `[data-canvas-item="${item.id}"]`,
    );
    if (el) return el.offsetHeight;
    if (item.kind === "text") return 36;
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
      (id === "eraser" && tool === "eraser") ||
      (id === "text" && tool === "text");
    return (
      <button
        type="button"
        title={label}
        aria-label={label}
        className={cn("ib", active && "on")}
        onClick={() => {
          if (id === "sticky") addNode("sticky");
          else if (id === "frame") addNode("frame");
          else {
            setTool(id as Tool);
            setLinkFromId(null);
            // Warna yang dipilih untuk alat gambar tidak boleh mengubah item
            // yang kebetulan masih terpilih.
            if (id === "pen" || id === "shape" || id === "text")
              setSelectedId(null);
          }
        }}
      >
        {icon}
      </button>
    );
  };

  const alignmentGuides = useMemo(() => {
    if (selectedId === null) return [];
    const pos = dragOffsets[selectedId];
    if (!pos) return [];
    const id = selectedId;
    const item = nodes.find((entry) => entry.id === id);
    if (!item) return [];
    const width = sizeOffsets[id]?.w ?? item.w;
    const height =
      sizeOffsets[id]?.h ??
      item.h ??
      (item.kind === "text" ? 36 : item.kind === "frame" ? 110 : 84);
    const ownX = [pos.x, pos.x + width / 2, pos.x + width];
    const ownY = [pos.y, pos.y + height / 2, pos.y + height];
    const vertical = new Set<number>();
    const horizontal = new Set<number>();
    for (const other of nodes) {
      if (other.id === id || other.kind === "stroke") continue;
      const otherH =
        other.h ||
        (other.kind === "text" ? 36 : other.kind === "frame" ? 110 : 84);
      for (const target of [
        other.x,
        other.x + other.w / 2,
        other.x + other.w,
      ]) {
        if (ownX.some((value) => Math.abs(value - target) < 0.5))
          vertical.add(target);
      }
      for (const target of [other.y, other.y + otherH / 2, other.y + otherH]) {
        if (ownY.some((value) => Math.abs(value - target) < 0.5))
          horizontal.add(target);
      }
    }
    return [
      ...[...vertical]
        .slice(0, 2)
        .map((value) => ({ axis: "x" as const, value })),
      ...[...horizontal]
        .slice(0, 2)
        .map((value) => ({ axis: "y" as const, value })),
    ];
  }, [dragOffsets, nodes, selectedId, sizeOffsets]);

  const minimap = useMemo(() => {
    if (nodes.length === 0) return null;
    let minX = Number.POSITIVE_INFINITY;
    let minY = Number.POSITIVE_INFINITY;
    let maxX = Number.NEGATIVE_INFINITY;
    let maxY = Number.NEGATIVE_INFINITY;
    for (const node of nodes) {
      const pos = posOf(node);
      const height = node.h || (node.kind === "text" ? 40 : 100);
      minX = Math.min(minX, pos.x);
      minY = Math.min(minY, pos.y);
      maxX = Math.max(maxX, pos.x + Math.max(30, node.w));
      maxY = Math.max(maxY, pos.y + Math.max(24, height));
    }
    const pad = 8;
    const width = 150;
    const height = 100;
    const scale = Math.min(
      (width - pad * 2) / Math.max(1, maxX - minX),
      (height - pad * 2) / Math.max(1, maxY - minY),
    );
    const rect = viewportRef.current?.getBoundingClientRect();
    const view = {
      x: -camera.x / camera.zoom,
      y: -camera.y / camera.zoom,
      w: (rect?.width ?? 800) / camera.zoom,
      h: (rect?.height ?? 600) / camera.zoom,
    };
    return { minX, minY, maxX, maxY, pad, width, height, scale, view };
    // posOf bergantung pada offset drag aktif; node query cukup menjadi input
    // stabil untuk minimap, sedangkan camera ikut memposisikan viewport.
  }, [nodes, camera, posOf]);

  const jumpMinimap = (event: React.MouseEvent<HTMLButtonElement>) => {
    if (!minimap) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const worldX =
      minimap.minX + (event.clientX - rect.left - minimap.pad) / minimap.scale;
    const worldY =
      minimap.minY + (event.clientY - rect.top - minimap.pad) / minimap.scale;
    const viewport = viewportRef.current?.getBoundingClientRect();
    setCamera((current) => ({
      ...current,
      x: (viewport?.width ?? 800) / 2 - worldX * current.zoom,
      y: (viewport?.height ?? 600) / 2 - worldY * current.zoom,
    }));
  };

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col">
      <Crumbs items={["Work", "Canvas"]} />
      <div
        ref={viewportRef}
        className={cn(
          "cv relative min-h-0 flex-1 touch-none select-none overflow-hidden",
          tool === "link" || tool === "eraser"
            ? "cursor-crosshair"
            : tool === "text"
              ? "cursor-text"
              : "cursor-default",
        )}
        style={{
          backgroundImage:
            "radial-gradient(oklch(1 0 0 / 9%) 1px, transparent 1px)",
          backgroundSize: `${22 * camera.zoom}px ${22 * camera.zoom}px`,
          backgroundPosition: `${camera.x}px ${camera.y}px`,
        }}
        onPointerDown={onBackgroundPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
      >
        <CanvasSwitcher activeId={canvasId} onSelect={selectCanvas} />
        {itemsQuery.isLoading ? (
          <div className="grid h-full place-items-center text-muted-foreground">
            <Loader2 className="size-5 animate-spin" />
          </div>
        ) : null}

        <div
          className="pop row cv-bottom"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <span className="note">
            {selectedItem ? t("1 selected") : t("{0} items", nodes.length)}
          </span>
          {(selectedItem && COLORABLE.has(selectedItem.kind)) ||
          tool === "pen" ||
          tool === "shape" ||
          tool === "text"
            ? COLOR_ORDER.map((color) => (
                <button
                  key={color}
                  type="button"
                  aria-label={t("Color {0}", color)}
                  title={t("Color {0}", color)}
                  className={cn(
                    "cv-swatch",
                    (selectedItem && COLORABLE.has(selectedItem.kind)
                      ? hueOf(selectedItem.color)
                      : ink) === color && "on",
                  )}
                  style={{ background: STROKE_HEX[color] }}
                  onClick={() => {
                    setInk(color);
                    if (selectedItem && COLORABLE.has(selectedItem.kind)) {
                      const patch: Partial<ItemState> = {
                        color: withModel(
                          selectedItem.kind,
                          color,
                          modelOf(selectedItem),
                        ),
                      };
                      if (selectedItem.kind === "component") {
                        const payload = parseCanvasUi(selectedItem.text);
                        if (payload)
                          patch.text = JSON.stringify({ ...payload, color });
                      }
                      commitItem(selectedItem, patch);
                    }
                  }}
                />
              ))
            : null}
          {selectedItem && MODELS[selectedItem.kind] ? (
            <span className="row cv-models">
              {MODELS[selectedItem.kind].map((model) => (
                <button
                  key={model}
                  type="button"
                  title={t(MODEL_LABEL[model])}
                  aria-label={t(MODEL_LABEL[model])}
                  aria-pressed={modelOf(selectedItem) === model}
                  className={cn(
                    "cv-model",
                    modelOf(selectedItem) === model && "on",
                  )}
                  onClick={() =>
                    commitItem(selectedItem, {
                      color: withModel(
                        selectedItem.kind,
                        hueOf(selectedItem.color),
                        model,
                      ),
                    })
                  }
                >
                  <i className={model} />
                </button>
              ))}
            </span>
          ) : null}
          {selectedItem &&
          (selectedItem.kind === "sticky" || selectedItem.kind === "frame") &&
          selectedItem.text.trim() ? (
            <button
              type="button"
              className="btn sm"
              onClick={() =>
                openQuickAdd("task", {
                  title: selectedItem.text.split("\n")[0].slice(0, 80),
                  description: selectedItem.text,
                })
              }
            >
              {t("Turn into task")}
            </button>
          ) : null}
          {nodes.length > 1 ? (
            <button type="button" className="btn sm" onClick={autoLayout}>
              {t("Auto layout")}
            </button>
          ) : null}
          <button
            type="button"
            className="ib"
            title={t("Delete selected item")}
            aria-label={t("Delete selected item")}
            disabled={selectedId === null || deleteItem.isPending}
            onClick={removeSelected}
          >
            <Trash2 />
          </button>
        </div>

        {/* Toolbar vertikal kiri ala mockup */}
        <div
          className="pop col cv-tools"
          onPointerDown={(event) => event.stopPropagation()}
        >
          {toolButton("select", <MousePointer2 />, t("Select"))}
          {toolButton("sticky", <StickyNote />, t("Add sticky"))}
          {toolButton("frame", <Frame />, t("Add frame"))}
          {toolButton("task", <CheckSquare />, t("Add task card"))}
          {toolButton("text", <Type />, t("Text: click the canvas and type"))}
          {toolButton("pen", <PenLine />, t("Freehand (pen)"))}
          {toolButton("shape", <Square />, t("Add shape"))}
          {toolButton(
            "eraser",
            <Eraser />,
            t("Eraser: click or drag across items"),
          )}
          {toolButton("link", <Link2 />, t("Connect"))}
          <button
            type="button"
            className="ib"
            title={t("Undo (Ctrl+Z)")}
            aria-label={t("Undo")}
            disabled={undoCount === 0}
            onClick={undo}
          >
            <Undo2 />
          </button>
          <button
            type="button"
            className="ib"
            title={t("Redo (Ctrl+Shift+Z)")}
            aria-label={t("Redo")}
            disabled={redoCount === 0}
            onClick={redo}
          >
            <Redo2 />
          </button>
        </div>

        {/* Task picker saat tool task aktif */}
        {tool === "shape" ? (
          <div
            className="pop cv-fly"
            style={{ width: 200 }}
            onPointerDown={(event) => event.stopPropagation()}
          >
            <p className="eyebrow px-1.5 pb-1.5">
              {t("Place a shape on the canvas")}
            </p>
            <div className="grid grid-cols-2 gap-1">
              {(
                [
                  ["rect", Square, t("Rectangle")],
                  ["ellipse", Circle, t("Ellipse")],
                  ["diamond", Diamond, "Diamond"],
                  ["arrow", ArrowRight, t("Arrow")],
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
            className="pop cv-fly"
            style={{ width: 240 }}
            onPointerDown={(event) => event.stopPropagation()}
          >
            <p className="eyebrow px-1.5 pb-1.5">
              {t("Place a task on the canvas")}
            </p>
            <div className="max-h-[280px] overflow-y-auto">
              {pickableTasks.length === 0 ? (
                <p className="px-1.5 py-2 text-[11px] text-muted-foreground/70">
                  {t("No active tasks left to place.")}
                </p>
              ) : (
                pickableTasks.map((task) => (
                  <button
                    key={task.id}
                    type="button"
                    className="flex w-full items-start gap-2 rounded-[8px] px-1.5 py-1.5 text-left text-[11.5px] transition-colors hover:bg-secondary/70"
                    onClick={() => addTaskCard(task)}
                  >
                    <span className={cn("chip", PRIORITY_CHIP[task.priority])}>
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
            <title>{t("Connectors between canvas items")}</title>
            <defs>
              <marker
                id="cv-arrow"
                viewBox="0 0 10 10"
                refX="9"
                refY="5"
                markerWidth="7"
                markerHeight="7"
                orient="auto-start-reverse"
              >
                <path d="M 0 0 L 10 5 L 0 10 z" className="cv-arrow" />
              </marker>
            </defs>
            {connectors.map((connector) => {
              const path = connectorPath(connector);
              if (!path) return null;
              const isSelected = selectedId === connector.id;
              const arrow = connector.text.startsWith(ARROW);
              const label = arrow ? connector.text.slice(1) : "";
              // Label di tengah garis, digeser ke sisi kanan arah panah, supaya
              // dua garis berlawanan arah tidak bertumpuk labelnya.
              const n = (path.match(/-?[\d.]+/g) ?? []).map(Number);
              const dirX = n[6] - n[0];
              const dirY = n[7] - n[1];
              const length = Math.hypot(dirX, dirY) || 1;
              const sideX = -dirY / length;
              const sideY = dirX / length;
              const midX = (n[0] + n[6]) / 2 + sideX * 10;
              const midY = (n[1] + n[7]) / 2 + sideY * 12;
              const anchor =
                sideX > 0.5 ? "start" : sideX < -0.5 ? "end" : "middle";
              return (
                <g key={connector.id}>
                  <path
                    d={path}
                    fill="none"
                    markerEnd={arrow ? "url(#cv-arrow)" : undefined}
                    strokeWidth={isSelected ? 2 : 1.5}
                    className={cn(
                      "pointer-events-auto cursor-pointer transition-colors",
                      "cv-link",
                      isSelected && "on",
                    )}
                    onPointerDown={(event) => {
                      event.stopPropagation();
                      setSelectedId(connector.id);
                    }}
                  />
                  {label ? (
                    <text
                      x={midX}
                      y={midY}
                      className={cn(
                        "cv-link-label pointer-events-auto cursor-pointer",
                        isSelected && "on",
                      )}
                      onPointerDown={(event) => {
                        event.stopPropagation();
                        setSelectedId(connector.id);
                      }}
                      textAnchor={anchor}
                      dominantBaseline="middle"
                    >
                      {label}
                    </text>
                  ) : null}
                </g>
              );
            })}
            {(() => {
              const from = linkDrag ? nodeById.get(linkDrag.fromId) : null;
              if (!linkDrag || !from) return null;
              const at = posOf(from);
              return (
                <line
                  x1={at.x + from.w / 2}
                  y1={at.y + heightOf(from) / 2}
                  x2={linkDrag.x}
                  y2={linkDrag.y}
                  className="cv-link-draft"
                />
              );
            })()}
            {penPoints && penPoints.length > 1 ? (
              <polyline
                points={penPoints.map((pt) => pt.join(",")).join(" ")}
                fill="none"
                stroke={STROKE_HEX[ink] ?? STROKE_HEX.amber}
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            ) : null}
          </svg>

          {alignmentGuides.map((guide) =>
            guide.axis === "x" ? (
              <div
                key={`x-${guide.value}`}
                className="cv-guide cv-guide-x"
                style={{ left: guide.value }}
              />
            ) : (
              <div
                key={`y-${guide.value}`}
                className="cv-guide cv-guide-y"
                style={{ top: guide.value }}
              />
            ),
          )}

          {[...nodes]
            .sort((a, b) => {
              const shell = (item: CanvasItem) => {
                const payload =
                  item.kind === "component"
                    ? parseCanvasUi(item.text ?? "")
                    : null;
                return payload && ["browser", "phone"].includes(payload.kind)
                  ? 0
                  : 1;
              };
              return shell(a) - shell(b);
            })
            .map((item) => {
              const pos = posOf(item);
              const size = sizeOffsets[item.id] ?? { w: item.w, h: item.h };
              const isSelected = selectedId === item.id;
              const isLinkSource = linkFromId === item.id;
              const isEditing = editingId === item.id;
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
                    item.kind === "stroke" && "pointer-events-none",
                    item.kind === "sticky" &&
                      cn("cv-sticky", hueOf(item.color), modelOf(item)),
                    item.kind === "frame" &&
                      cn("card pad cv-frame", hueOf(item.color), modelOf(item)),
                    item.kind === "text" && "cv-text",
                    item.kind === "task" && "card cv-task",
                    isSelected && "cv-sel",
                    isLinkSource && "ring-2 ring-amber-300",
                    tool === "select" &&
                      !isEditing &&
                      "cursor-grab active:cursor-grabbing",
                  )}
                  style={{
                    left: pos.x,
                    top: pos.y,
                    width: size.w,
                    // Tinggi hasil resize jadi batas bawah; isi yang lebih
                    // panjang tetap menambah tinggi, tidak terpotong.
                    minHeight: Math.max(
                      size.h,
                      item.kind === "frame"
                        ? 110
                        : item.kind === "task" ||
                            item.kind === "text" ||
                            item.kind === "shape" ||
                            item.kind === "component"
                          ? 0
                          : 84,
                    ),
                    // Teks membesar mengikuti lebarnya (260 = lebar awal).
                    fontSize:
                      item.kind === "text"
                        ? Math.round(22 * (size.w / 260))
                        : undefined,
                    color:
                      item.kind === "text"
                        ? hueOf(item.color) === "zinc"
                          ? "var(--fg)"
                          : (STROKE_HEX[hueOf(item.color)] ?? "var(--fg)")
                        : undefined,
                    height:
                      item.kind === "stroke"
                        ? item.h
                        : item.kind === "shape" || item.kind === "component"
                          ? size.h
                          : undefined,
                  }}
                  onPointerDown={(event) => onItemPointerDown(event, item)}
                  onPointerMove={onPointerMove}
                  onPointerUp={onPointerUp}
                  onDoubleClick={(event) => {
                    event.stopPropagation();
                    // Klik dua kali di dalam editor memilih kata, bukan mulai ulang.
                    if (isEditing) return;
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
                      const hex =
                        STROKE_HEX[hueOf(item.color)] ?? STROKE_HEX.amber;
                      return (
                        <svg
                          className="h-full w-full overflow-visible"
                          role="img"
                          aria-label={t("Pen stroke")}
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
                      const hex =
                        STROKE_HEX[hueOf(item.color)] ?? STROKE_HEX.amber;
                      const common = {
                        fill: `${hex}22`,
                        stroke: hex,
                        strokeWidth: 2,
                      } as const;
                      const kind = shapeKind(item);
                      const label = shapeLabel(item);
                      return (
                        <>
                          <svg
                            className="h-full w-full overflow-visible"
                            role="img"
                            aria-label={`Shape ${kind}`}
                          >
                            {kind === "ellipse" ? (
                              <ellipse
                                cx={size.w / 2}
                                cy={size.h / 2}
                                rx={size.w / 2 - 2}
                                ry={size.h / 2 - 2}
                                {...common}
                              />
                            ) : kind === "diamond" ? (
                              <polygon
                                points={`${size.w / 2},2 ${size.w - 2},${size.h / 2} ${size.w / 2},${size.h - 2} 2,${size.h / 2}`}
                                {...common}
                              />
                            ) : kind === "arrow" ? (
                              <g {...common} strokeLinecap="round">
                                <line
                                  x1="4"
                                  y1={size.h / 2}
                                  x2={size.w - 26}
                                  y2={size.h / 2}
                                />
                                <polyline
                                  points={`${size.w - 34},${size.h / 2 - 12} ${size.w - 4},${size.h / 2} ${size.w - 34},${size.h / 2 + 12}`}
                                  fill="none"
                                />
                              </g>
                            ) : (
                              <rect
                                x="2"
                                y="2"
                                width={size.w - 4}
                                height={size.h - 4}
                                rx="8"
                                {...common}
                              />
                            )}
                          </svg>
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
                              placeholder={t("Write here…")}
                              className="cv-shape-label in"
                            />
                          ) : label ? (
                            <p className="cv-shape-label">{label}</p>
                          ) : null}
                        </>
                      );
                    })()
                  ) : item.kind === "component" ? (
                    (() => {
                      const payload = parseCanvasUi(item.text);
                      return payload ? (
                        isEditing ? (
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
                            placeholder={t("Write here…")}
                            className="cv-text-in"
                          />
                        ) : (
                          <CanvasUiComponent payload={payload} />
                        )
                      ) : (
                        <p className="text-[11.5px] italic text-muted-foreground">
                          {t("UI component could not be read.")}
                        </p>
                      );
                    })()
                  ) : item.kind === "task" ? (
                    linkedTask ? (
                      <>
                        <div className="row">
                          <span
                            className={cn(
                              "cb",
                              linkedTask.status === "done" && "done",
                            )}
                          />
                          <span className="id dim" style={{ fontSize: 10.5 }}>
                            {taskCode(linkedTask)}
                          </span>
                          <span
                            className={cn(
                              "chip sp",
                              PRIORITY_CHIP[linkedTask.priority],
                            )}
                          >
                            {linkedTask.priority}
                          </span>
                        </div>
                        <p
                          style={{
                            fontWeight: 600,
                            fontSize: 12.5,
                            marginTop: 6,
                          }}
                        >
                          {linkedTask.title}
                        </p>
                      </>
                    ) : (
                      <p className="text-[11.5px] italic text-muted-foreground">
                        {t("Task not found. It may have been deleted.")}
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
                      placeholder={t("Write here…")}
                      className={cn(
                        "w-full flex-1 resize-none outline-none",
                        item.kind === "text"
                          ? "cv-text-in"
                          : "min-h-[60px] rounded-md border border-border/60 bg-background/70 p-2 text-[12px] leading-relaxed text-foreground placeholder:text-muted-foreground/60",
                      )}
                      rows={
                        item.kind === "text"
                          ? Math.max(1, editText.split("\n").length)
                          : undefined
                      }
                    />
                  ) : item.kind === "text" ? (
                    <p className="cv-text-out">{item.text}</p>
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
                        item.text ? "text-foreground/90" : "",
                        !item.text &&
                          item.kind !== "sticky" &&
                          "italic text-muted-foreground",
                        !item.text && item.kind === "sticky" && "opacity-50",
                      )}
                    >
                      {item.text ||
                        (item.kind === "frame"
                          ? t("Empty frame. Double-click to write")
                          : t("Empty sticky. Double-click"))}
                    </p>
                  )}
                  {isSelected &&
                  tool === "select" &&
                  !isEditing &&
                  LINKABLE.has(item.kind)
                    ? (["t", "r", "b", "l"] as const).map((side) => (
                        // biome-ignore lint/a11y/noStaticElementInteractions: titik sambung berbasis pointer events, sama seperti pegangan resize
                        <span
                          key={side}
                          className={cn("cv-port", side)}
                          title={t("Drag to another item to connect")}
                          onPointerDown={(event) =>
                            onPortPointerDown(event, item)
                          }
                          onDoubleClick={(event) => event.stopPropagation()}
                        />
                      ))
                    : null}
                  {isSelected &&
                  tool === "select" &&
                  !isEditing &&
                  item.kind !== "stroke" ? (
                    // biome-ignore lint/a11y/noStaticElementInteractions: pegangan resize berbasis pointer events, sama seperti drag item
                    <span
                      className="cv-resize"
                      title={t("Drag to resize")}
                      onPointerDown={(event) =>
                        onResizePointerDown(event, item)
                      }
                      onPointerMove={onPointerMove}
                      onPointerUp={onPointerUp}
                      onDoubleClick={(event) => event.stopPropagation()}
                    />
                  ) : null}
                </div>
              );
            })}
        </div>

        {nodes.length === 0 && !itemsQuery.isLoading ? (
          <div className="pointer-events-none absolute inset-0 grid place-items-center">
            <div className="text-center">
              <p className="text-[13px] font-semibold text-muted-foreground">
                {t("The canvas is empty")}
              </p>
              <p className="mt-1 text-[11px] text-muted-foreground/70">
                {t(
                  "Add a sticky, frame, or task card from the left toolbar. Connect them with the link tool.",
                )}
              </p>
            </div>
          </div>
        ) : null}

        {minimap ? (
          <button
            type="button"
            className="pop cv-minimap"
            aria-label={t("Canvas minimap")}
            onClick={jumpMinimap}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") fitView();
            }}
            onPointerDown={(event) => event.stopPropagation()}
          >
            {nodes.map((node) => {
              const pos = posOf(node);
              const height = node.h || (node.kind === "text" ? 40 : 100);
              return (
                <span
                  key={node.id}
                  className={cn("cv-mini-item", hueOf(node.color))}
                  style={{
                    left: minimap.pad + (pos.x - minimap.minX) * minimap.scale,
                    top: minimap.pad + (pos.y - minimap.minY) * minimap.scale,
                    width: Math.max(3, Math.max(30, node.w) * minimap.scale),
                    height: Math.max(2, Math.max(24, height) * minimap.scale),
                  }}
                />
              );
            })}
            <span
              className="cv-mini-view"
              style={{
                left:
                  minimap.pad + (minimap.view.x - minimap.minX) * minimap.scale,
                top:
                  minimap.pad + (minimap.view.y - minimap.minY) * minimap.scale,
                width: minimap.view.w * minimap.scale,
                height: minimap.view.h * minimap.scale,
              }}
            />
          </button>
        ) : null}

        <div
          className="pop row cv-zoom"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <button
            type="button"
            className="ib"
            aria-label={t("Zoom out")}
            onClick={() =>
              setCamera((current) => ({
                ...current,
                zoom: clampZoom(current.zoom - 0.15),
              }))
            }
          >
            <Minus />
          </button>
          <b style={{ fontSize: 12, width: 40, textAlign: "center" }}>
            {Math.round(camera.zoom * 100)}%
          </b>
          <button
            type="button"
            className="ib"
            aria-label={t("Zoom in")}
            onClick={() =>
              setCamera((current) => ({
                ...current,
                zoom: clampZoom(current.zoom + 0.15),
              }))
            }
          >
            <Plus />
          </button>
          <button
            type="button"
            className="ib"
            aria-label={t("Export PNG")}
            title={t("Export PNG")}
            onClick={() => void exportCanvas("png")}
          >
            <Download />
          </button>
          <button
            type="button"
            className="ib cv-export-svg"
            aria-label={t("Export SVG")}
            title={t("Export SVG")}
            onClick={() => void exportCanvas("svg")}
          >
            SVG
          </button>
          <button
            type="button"
            className="ib"
            aria-label={t("Fit to screen")}
            onClick={fitView}
          >
            <Maximize />
          </button>
        </div>

        {tool === "link" ? (
          <div className="chip a cv-hint">
            {linkFromId === null
              ? t("Click the first item to start a connection")
              : t("Click the second item to finish the connection")}
          </div>
        ) : null}
      </div>
    </div>
  );
}
