import { call, callParsed } from "./client";
import {
  type CanvasItem,
  canvasItemSchema,
  canvasItemsSchema,
} from "./schemas";

export type CanvasItemInput = {
  kind: "sticky" | "frame" | "task" | "connector" | "stroke" | "shape";
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
  fromId?: number | null;
  toId?: number | null;
};

export type CanvasItemUpdate = {
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  color: string;
};

export function listCanvasItems(): Promise<CanvasItem[]> {
  return callParsed("list_canvas_items", (value) =>
    canvasItemsSchema.parse(value),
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
