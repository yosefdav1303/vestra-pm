import {
  Background,
  Controls,
  Handle,
  MarkerType,
  Position,
  ReactFlow,
  useNodesState,
  type Edge as FlowEdge,
  type Node as FlowNode,
  type NodeProps,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { useQueryClient } from "@tanstack/react-query";
import { Plus, Printer, Shapes, Trash2, X } from "lucide-react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import {
  addNode,
  type Box,
  DIAGRAM_COLORS,
  DIAGRAM_SHAPES,
  type Diagram,
  type DiagramNode,
  type DiagramShape,
  diagramBounds,
  edgeLine,
  NODE_H,
  NODE_W,
  removeNode,
  wrapLabel,
} from "@/renderer/lib/diagram";
import { printHtml, svgHtml } from "@/renderer/lib/document-html";
import { t } from "@/renderer/lib/i18n";
import { createCanvas, createCanvasItem } from "@/renderer/lib/ipc/canvas";
import { exportImage } from "@/renderer/lib/ipc/documents";
import { queryKeys } from "@/renderer/lib/query/keys";
import { cn } from "@/renderer/lib/utils";

const SHAPE_NAME: Record<DiagramShape, string> = {
  rect: "Box",
  rounded: "Rounded",
  ellipse: "Oval",
  diamond: "Diamond",
};

type VestraNodeData = { node: DiagramNode; selected: boolean };

function VestraFlowNode({ data }: NodeProps) {
  const { node, selected } = data as unknown as VestraNodeData;
  const color = DIAGRAM_COLORS[node.color] ?? DIAGRAM_COLORS.zinc;
  return (
    <div
      className="asst-rf-node"
      style={{
        width: NODE_W,
        height: NODE_H,
        background: color.fill,
        borderColor: selected ? "#111111" : color.stroke,
        borderRadius:
          node.shape === "ellipse" ? "50%" : node.shape === "rounded" ? 14 : 2,
        clipPath:
          node.shape === "diamond"
            ? "polygon(50% 0, 100% 50%, 50% 100%, 0 50%)"
            : undefined,
      }}
    >
      <Handle type="target" position={Position.Top} style={{ opacity: 0 }} />
      <span>{wrapLabel(node.label, 24).join("\n")}</span>
      <Handle type="source" position={Position.Bottom} style={{ opacity: 0 }} />
    </div>
  );
}

const flowNodeTypes = { vestra: VestraFlowNode };

function toFlowNodes(diagram: Diagram, selected: string | null): FlowNode[] {
  return diagram.nodes.map((item) => ({
    id: item.id,
    type: "vestra",
    position: { x: item.x, y: item.y },
    data: { node: item, selected: item.id === selected },
  }));
}

function NodeShape({
  node,
  selected,
}: {
  node: DiagramNode;
  selected: boolean;
}) {
  const color = DIAGRAM_COLORS[node.color] ?? DIAGRAM_COLORS.zinc;
  const paint = {
    fill: color.fill,
    stroke: selected ? "#111111" : color.stroke,
    strokeWidth: selected ? 2.5 : 1.5,
  };
  const { x, y } = node;
  if (node.shape === "ellipse")
    return (
      <ellipse
        cx={x + NODE_W / 2}
        cy={y + NODE_H / 2}
        rx={NODE_W / 2}
        ry={NODE_H / 2}
        {...paint}
      />
    );
  if (node.shape === "diamond")
    return (
      <polygon
        points={`${x + NODE_W / 2},${y} ${x + NODE_W},${y + NODE_H / 2} ${x + NODE_W / 2},${y + NODE_H} ${x},${y + NODE_H / 2}`}
        {...paint}
      />
    );
  return (
    <rect
      x={x}
      y={y}
      width={NODE_W}
      height={NODE_H}
      rx={node.shape === "rounded" ? 14 : 2}
      {...paint}
    />
  );
}

/** Menggambar SVG ke bitmap 2× dengan latar putih. */
async function rasterize(
  svg: SVGSVGElement,
  type: "image/png" | "image/jpeg",
): Promise<Uint8Array> {
  const copy = svg.cloneNode(true) as SVGSVGElement;
  for (const mark of copy.querySelectorAll("[data-selected]")) {
    const shape = mark.firstElementChild;
    shape?.setAttribute("stroke-width", "1.5");
    shape?.setAttribute(
      "stroke",
      mark.getAttribute("data-stroke") ?? "#71717a",
    );
  }
  const box = svg.viewBox.baseVal;
  copy.setAttribute("width", String(box.width));
  copy.setAttribute("height", String(box.height));
  const source = new XMLSerializer().serializeToString(copy);
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(source)}`;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(box.width * 2);
  canvas.height = Math.round(box.height * 2);
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Canvas is not available");
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, type, 0.92),
  );
  if (!blob) throw new Error("Could not render the image");
  return new Uint8Array(await blob.arrayBuffer());
}

/**
 * Panel kanan Assistant: diagram hasil AI di atas kertas putih (sama dengan
 * hasil ekspor). Klik simpul untuk mengubah teks, bentuk, dan warna; seret
 * untuk memindahkan.
 */
export function AssistantDiagram({
  diagram,
  onChange,
  onClose,
}: {
  diagram: Diagram;
  onChange: (next: Diagram) => void;
  onClose: () => void;
}) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<{ id: string; dx: number; dy: number } | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Selama menyeret, bingkai gambar dibekukan supaya simpul mengikuti kursor.
  const [held, setHeld] = useState<Box | null>(null);
  const box = held ?? diagramBounds(diagram);
  const release = () => {
    drag.current = null;
    setHeld(null);
  };
  const node = diagram.nodes.find((item) => item.id === selected) ?? null;

  const patch = (id: string, change: Partial<DiagramNode>) =>
    onChange({
      ...diagram,
      nodes: diagram.nodes.map((item) =>
        item.id === id ? { ...item, ...change } : item,
      ),
    });

  const world = (event: PointerEvent) => {
    const rect = svg.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return { x: 0, y: 0 };
    const scale = Math.max(box.w / rect.width, box.h / rect.height);
    // Gambar diletakkan di tengah (xMidYMid), jadi sisa ruang dibagi dua.
    return {
      x:
        box.x +
        box.w / 2 +
        (event.clientX - rect.left - rect.width / 2) * scale,
      y:
        box.y +
        box.h / 2 +
        (event.clientY - rect.top - rect.height / 2) * scale,
    };
  };

  const run = async (work: () => Promise<string | null | undefined>) => {
    setBusy(true);
    try {
      const path = await work();
      if (path) toast.success(t("Saved to {0}", path));
    } catch (error) {
      toast.error(String(error));
    } finally {
      setBusy(false);
    }
  };

  const save = (format: "png" | "jpg") =>
    run(async () => {
      if (!svg.current) return null;
      const bytes = await rasterize(
        svg.current,
        format === "png" ? "image/png" : "image/jpeg",
      );
      return exportImage(diagram.title, format, bytes);
    });

  const print = () => {
    if (!svg.current) return;
    setSelected(null);
    // Tunggu render tanpa garis pilihan sebelum menyalin SVG.
    requestAnimationFrame(() => {
      if (svg.current)
        printHtml(
          svgHtml(
            diagram.title,
            new XMLSerializer().serializeToString(svg.current),
          ),
        );
    });
  };

  const openInCanvas = () =>
    run(async () => {
      const canvas = await createCanvas(diagram.title || t("Diagram"));
      const ids = new Map<string, number>();
      for (const item of diagram.nodes) {
        const shape = await createCanvasItem({
          kind: "shape",
          x: item.x,
          y: item.y,
          w: NODE_W,
          h: NODE_H,
          // Baris pertama jenis bentuk, sesudahnya teks langkah.
          text: [item.shape === "rounded" ? "rect" : item.shape, item.label]
            .filter(Boolean)
            .join("\n"),
          color: item.color,
          canvasId: canvas.id,
        });
        ids.set(item.id, shape.id);
      }
      for (const edge of diagram.edges) {
        const fromId = ids.get(edge.from);
        const toId = ids.get(edge.to);
        if (fromId === undefined || toId === undefined || fromId === toId)
          continue;
        await createCanvasItem({
          kind: "connector",
          x: 0,
          y: 0,
          w: 0,
          h: 0,
          // "→" menandai garis berpanah; sisanya label cabang.
          text: `→${edge.label}`,
          color: "amber",
          fromId,
          toId,
          canvasId: canvas.id,
        });
      }
      localStorage.setItem("vestra.canvas.active", String(canvas.id));
      // Daftar canvas dimuat ulang walau halaman Canvas sedang tertutup;
      // kalau tidak, canvas baru dianggap tidak ada dan dialihkan ke Main.
      await queryClient.refetchQueries({ queryKey: queryKeys.canvas });
      navigate("/canvas");
      return null;
    });

  const [flowNodes, setFlowNodes, onFlowNodesChange] =
    useNodesState<FlowNode>(toFlowNodes(diagram, selected));
  // React Flow controlled: perubahan drag/seleksi diterapkan ke state lokal,
  // lalu state disinkronkan lagi saat model diagram berubah dari editor bawah.
  useEffect(() => {
    setFlowNodes(toFlowNodes(diagram, selected));
  }, [diagram, selected]);
  const flowEdges: FlowEdge[] = diagram.edges.map((edge, index) => ({
    id: `${edge.from}-${edge.to}-${index}`,
    source: edge.from,
    target: edge.to,
    label: edge.label || undefined,
    markerEnd: { type: MarkerType.ArrowClosed, color: "#52525b" },
    style: { stroke: "#52525b", strokeWidth: 1.5 },
    labelStyle: { fill: "#3f3f46", fontSize: 11 },
    labelBgStyle: { fill: "#ffffff", fillOpacity: 0.9 },
  }));

  return (
    <aside className="col asst-doc" aria-label={t("Diagram")}>
      <div className="row asst-doc-bar">
        <span className="eyebrow grow">{t("Diagram")}</span>
        <button
          type="button"
          className="btn sm"
          disabled={busy}
          onClick={() => save("png")}
        >
          PNG
        </button>
        <button
          type="button"
          className="btn sm"
          disabled={busy}
          onClick={() => save("jpg")}
        >
          JPG
        </button>
        <button type="button" className="btn sm" onClick={print}>
          <Printer />
          PDF
        </button>
        <button
          type="button"
          className="btn sm"
          disabled={busy}
          onClick={openInCanvas}
        >
          <Shapes />
          {t("Open in Canvas")}
        </button>
        <button
          type="button"
          className="ib"
          aria-label={t("Close diagram")}
          onClick={onClose}
        >
          <X />
        </button>
      </div>
      <div className="asst-dg-head">
        <input
          className="asst-doc-title"
          value={diagram.title}
          aria-label={t("Diagram title")}
          placeholder={t("Untitled")}
          onChange={(event) =>
            onChange({ ...diagram, title: event.target.value })
          }
        />
      </div>
      <div className="asst-dg-paper">
        <ReactFlow
          nodes={flowNodes}
          edges={flowEdges}
          nodeTypes={flowNodeTypes}
          fitView
          minZoom={0.35}
          maxZoom={1.6}
          nodesConnectable={false}
          edgesFocusable={false}
          onNodesChange={onFlowNodesChange}
          onNodeClick={(_, item) => setSelected(item.id)}
          onNodeDragStop={(_, item) =>
            patch(item.id, {
              x: Math.round(item.position.x),
              y: Math.round(item.position.y),
            })
          }
        >
          <Background color="#e4e4e7" gap={18} />
          <Controls showInteractive={false} />
        </ReactFlow>
        <svg
          className="asst-dg-export"
          ref={svg}
          xmlns="http://www.w3.org/2000/svg"
          viewBox={`${box.x} ${box.y} ${box.w} ${box.h}`}
          role="img"
          aria-label={diagram.title}
          fontFamily="Segoe UI, Arial, sans-serif"
          onPointerDown={() => setSelected(null)}
          onPointerMove={(event) => {
            if (!drag.current) return;
            const at = world(event);
            patch(drag.current.id, {
              x: Math.round(at.x - drag.current.dx),
              y: Math.round(at.y - drag.current.dy),
            });
          }}
          onPointerUp={release}
          onPointerLeave={release}
        >
          <defs>
            <marker
              id="asst-dg-arrow"
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              orient="auto-start-reverse"
            >
              <path d="M0,0 L10,5 L0,10 z" fill="#52525b" />
            </marker>
          </defs>
          {diagram.edges.map((edge, index) => {
            const from = diagram.nodes.find((item) => item.id === edge.from);
            const to = diagram.nodes.find((item) => item.id === edge.to);
            if (!from || !to || from === to) return null;
            const line = edgeLine(from, to);
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: panah tidak punya id dan urutannya tetap
              <g key={index}>
                <line
                  {...line}
                  stroke="#52525b"
                  strokeWidth={1.5}
                  markerEnd="url(#asst-dg-arrow)"
                />
                {edge.label ? (
                  <text
                    x={(line.x1 + line.x2) / 2}
                    y={(line.y1 + line.y2) / 2 - 5}
                    textAnchor="middle"
                    fontSize={11}
                    fill="#3f3f46"
                    stroke="#ffffff"
                    strokeWidth={3}
                    paintOrder="stroke"
                  >
                    {edge.label}
                  </text>
                ) : null}
              </g>
            );
          })}
          {diagram.nodes.map((item) => {
            const lines = wrapLabel(item.label);
            const top = item.y + NODE_H / 2 - (lines.length - 1) * 8 + 4;
            const rows = lines.map((line, at) => ({ line, y: top + at * 16 }));
            const on = item.id === selected;
            return (
              <g
                key={item.id}
                className="asst-dg-node"
                data-node={item.id}
                {...(on
                  ? {
                      "data-selected": "",
                      "data-stroke": (
                        DIAGRAM_COLORS[item.color] ?? DIAGRAM_COLORS.zinc
                      ).stroke,
                    }
                  : {})}
                onPointerDown={(event) => {
                  event.stopPropagation();
                  const at = world(event);
                  drag.current = {
                    id: item.id,
                    dx: at.x - item.x,
                    dy: at.y - item.y,
                  };
                  setHeld(box);
                  setSelected(item.id);
                }}
              >
                <NodeShape node={item} selected={on} />
                <text
                  x={item.x + NODE_W / 2}
                  textAnchor="middle"
                  fontSize={12.5}
                  fill="#18181b"
                >
                  {rows.map((row) => (
                    <tspan key={row.y} x={item.x + NODE_W / 2} y={row.y}>
                      {row.line}
                    </tspan>
                  ))}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
      <div className="asst-dg-tools">
        {node ? (
          <>
            <input
              className="inp"
              value={node.label}
              aria-label={t("Step text")}
              placeholder={t("Step text")}
              // biome-ignore lint/a11y/noAutofocus: memilih langkah berarti ingin mengubah teksnya
              autoFocus={node.label === ""}
              onChange={(event) =>
                patch(node.id, { label: event.target.value })
              }
            />
            <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
              {DIAGRAM_SHAPES.map((shape) => (
                <button
                  key={shape}
                  type="button"
                  className={cn("btn sm", node.shape === shape && "p")}
                  aria-pressed={node.shape === shape}
                  onClick={() => patch(node.id, { shape })}
                >
                  {t(SHAPE_NAME[shape])}
                </button>
              ))}
              <span className="grow" />
              {Object.entries(DIAGRAM_COLORS).map(([name, color]) => (
                <button
                  key={name}
                  type="button"
                  className={cn("asst-dg-swatch", node.color === name && "on")}
                  style={{ background: color.fill, borderColor: color.stroke }}
                  aria-label={t("Color {0}", name)}
                  aria-pressed={node.color === name}
                  onClick={() => patch(node.id, { color: name })}
                />
              ))}
            </div>
          </>
        ) : (
          <p className="note">
            {t(
              "Click a step to change its text, shape or color. Drag to move it.",
            )}
          </p>
        )}
        <div className="row" style={{ gap: 6 }}>
          <button
            type="button"
            className="btn sm"
            onClick={() => {
              const next = addNode(diagram, selected);
              onChange(next);
              setSelected(next.nodes[next.nodes.length - 1].id);
            }}
          >
            <Plus />
            {node ? t("Add next step") : t("Add step")}
          </button>
          {node ? (
            <button
              type="button"
              className="btn sm"
              onClick={() => {
                onChange(removeNode(diagram, node.id));
                setSelected(null);
              }}
            >
              <Trash2 />
              {t("Delete step")}
            </button>
          ) : null}
        </div>
      </div>
    </aside>
  );
}
