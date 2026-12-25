import type { AnnotationItem, CropBox } from "../types/snapclip";
import { MIN_LENS_RADIUS, type Point } from "./annotations";
import { MIN_CROP_SIZE } from "./canvasExport";

export type CropHandle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export type CropDrag =
  | { kind: "create"; anchorX: number; anchorY: number }
  | { kind: "move"; startX: number; startY: number; initial: CropBox }
  | { kind: "resize"; handle: CropHandle; initial: CropBox };

interface Size {
  width: number;
  height: number;
}

export function dragCrop(drag: CropDrag, mouse: Point, picture: Size): CropBox {
  switch (drag.kind) {
    case "create":
      return {
        x: Math.round(Math.min(drag.anchorX, mouse.x)),
        y: Math.round(Math.min(drag.anchorY, mouse.y)),
        width: Math.round(Math.abs(mouse.x - drag.anchorX)),
        height: Math.round(Math.abs(mouse.y - drag.anchorY)),
      };
    case "move": {
      const { width, height, x, y } = drag.initial;
      const left = Math.max(0, Math.min(picture.width - width, x + mouse.x - drag.startX));
      const top = Math.max(0, Math.min(picture.height - height, y + mouse.y - drag.startY));
      return { x: Math.round(left), y: Math.round(top), width, height };
    }
    case "resize":
      return resizeCrop(drag.handle, drag.initial, mouse, picture);
  }
}

function resizeCrop(handle: CropHandle, initial: CropBox, mouse: Point, picture: Size): CropBox {
  let left = initial.x;
  let right = initial.x + initial.width;
  let top = initial.y;
  let bottom = initial.y + initial.height;

  if (handle.includes("w")) left = Math.max(0, Math.min(right - MIN_CROP_SIZE, mouse.x));
  if (handle.includes("e")) right = Math.min(picture.width, Math.max(left + MIN_CROP_SIZE, mouse.x));
  if (handle.includes("n")) top = Math.max(0, Math.min(bottom - MIN_CROP_SIZE, mouse.y));
  if (handle.includes("s")) bottom = Math.min(picture.height, Math.max(top + MIN_CROP_SIZE, mouse.y));

  return {
    x: Math.round(left),
    y: Math.round(top),
    width: Math.max(MIN_CROP_SIZE, Math.round(right - left)),
    height: Math.max(MIN_CROP_SIZE, Math.round(bottom - top)),
  };
}

export function extendPenStroke(stroke: AnnotationItem, mouse: Point): AnnotationItem | null {
  const drawn = stroke.points ?? [{ x: stroke.x1, y: stroke.y1 }];
  const last = drawn[drawn.length - 1];
  if (last && Math.hypot(mouse.x - last.x, mouse.y - last.y) < 2) return null;

  const points = [...drawn, { x: mouse.x, y: mouse.y }];
  const box = { x1: points[0].x, y1: points[0].y, x2: points[0].x, y2: points[0].y };
  for (const { x, y } of points) {
    box.x1 = Math.min(box.x1, x);
    box.x2 = Math.max(box.x2, x);
    box.y1 = Math.min(box.y1, y);
    box.y2 = Math.max(box.y2, y);
  }
  return { ...stroke, ...box, points };
}

export function straightenEnd(shape: AnnotationItem, mouse: Point): Point {
  const dx = mouse.x - shape.x1;
  const dy = mouse.y - shape.y1;
  if (shape.tool === "line") {
    const length = Math.hypot(dx, dy);
    const angle = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
    return { x: shape.x1 + Math.cos(angle) * length, y: shape.y1 + Math.sin(angle) * length };
  }
  if (shape.tool === "ellipse") {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    return { x: shape.x1 + (dx >= 0 ? side : -side), y: shape.y1 + (dy >= 0 ? side : -side) };
  }
  return mouse;
}

export function isWorthKeeping(item: AnnotationItem): boolean {
  const width = Math.abs(item.x2 - item.x1);
  const height = Math.abs(item.y2 - item.y1);
  switch (item.tool) {
    case "pen":
      return (item.points?.length ?? 0) >= 2;
    case "magnify":
      return (item.radius ?? 0) >= MIN_LENS_RADIUS;
    case "spotlight":
      return width > 4 && height > 4;
    default:
      return Math.hypot(width, height) > 3;
  }
}

export function nextStepNumber(items: AnnotationItem[]): number {
  const numbers = items.filter((item) => item.tool === "step").map((item) => item.stepNumber ?? 0);
  return Math.max(0, ...numbers) + 1;
}
