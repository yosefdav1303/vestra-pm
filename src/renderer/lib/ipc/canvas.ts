import { z } from "zod";
import { call, callParsed } from "./client";
import {
  type CanvasItem,
  canvasItemSchema,
  canvasItemsSchema,
} from "./schemas";

export type CanvasItemInput = {
  kind:
    | "sticky"
    | "frame"
    | "task"
    | "connector"
    | "stroke"
    | "shape"
    | "text"
    | "component";
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
  fromId?: number | null;
  toId?: number | null;
  canvasId?: number;
};

const canvasSchema = z.object({
  id: z.number().int(),
  name: z.string(),
  items: z.number().int(),
});
export type Canvas = z.infer<typeof canvasSchema>;

export function listCanvases(): Promise<Canvas[]> {
  return callParsed("list_canvases", (value) =>
    z.array(canvasSchema).parse(value),
  );
}

export function createCanvas(name: string): Promise<Canvas> {
  return callParsed("create_canvas", (value) => canvasSchema.parse(value), {
    name,
  });
}

export function renameCanvas(id: number, name: string): Promise<void> {
  return call<void>("rename_canvas", { canvasId: id, name });
}

export function deleteCanvas(id: number): Promise<void> {
  return call<void>("delete_canvas", { canvasId: id });
}

export type CanvasItemUpdate = {
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
};

export function listCanvasItems(canvasId = 1): Promise<CanvasItem[]> {
  return callParsed(
    "list_canvas_items",
    (value) => canvasItemsSchema.parse(value),
    { canvasId },
  );
}

export function createCanvasItem(input: CanvasItemInput): Promise<CanvasItem> {
  return callParsed(
    "create_canvas_item",
    (value) => canvasItemSchema.parse(value),
    {
      ...input,
      fromId: input.fromId ?? null,
      toId: input.toId ?? null,
      canvasId: input.canvasId ?? 1,
    },
  );
}

export function updateCanvasItem(
  id: number,
  input: CanvasItemUpdate,
): Promise<CanvasItem> {
  return callParsed(
    "update_canvas_item",
    (value) => canvasItemSchema.parse(value),
    {
      itemId: id,
      ...input,
    },
  );
}

export function deleteCanvasItem(id: number): Promise<void> {
  return call<void>("delete_canvas_item", { itemId: id });
}
