import type { AnnotationItem, CropBox, TextStyle } from "../types/snapclip";

export interface Point {
  x: number;
  y: number;
}

export interface Bounds {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export const TEXT_FONTS = [
  { label: "Clean", family: "Segoe UI" },
  { label: "Impact", family: "Impact" },
  { label: "Arial", family: "Arial" },
  { label: "Georgia", family: "Georgia" },
  { label: "Typewriter", family: "Consolas" },
  { label: "Comic", family: "Comic Sans MS" },
] as const;

export const TEXT_MIN_SIZE = 12;
export const TEXT_MAX_SIZE = 160;
export const MIN_LENS_RADIUS = 6;
const TEXT_PAD_X = 8;
const TEXT_PAD_Y = 5;
const STEP_BASE_RADIUS = 13;

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(Math.max(lo, hi), v));

export function newAnnotationId(): string {
  return `ann-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
}

export function brightness(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  return (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
}

export function stepRadius(item: AnnotationItem): number {
  return item.radius ?? STEP_BASE_RADIUS + item.strokeWidth;
}

let measureCtx: CanvasRenderingContext2D | null = null;

export function textFont(item: AnnotationItem): string {
  const size = item.fontSize ?? 24;
  return `${item.bold === false ? 400 : 700} ${size}px "${item.fontFamily ?? "Segoe UI"}", system-ui, sans-serif`;
}

export function textLines(item: AnnotationItem): string[] {
  return (item.text ?? "").split("\n");
}

export const textLineHeight = (item: AnnotationItem) => Math.round((item.fontSize ?? 24) * 1.25);

export function fitText(item: AnnotationItem): AnnotationItem {
  measureCtx ??= document.createElement("canvas").getContext("2d");
  const lines = textLines(item);
  let width = 0;
  if (measureCtx) {
    measureCtx.font = textFont(item);
    for (const line of lines) width = Math.max(width, measureCtx.measureText(line).width);
  }
  return {
    ...item,
    x2: item.x1 + Math.max(4, Math.ceil(width)),
    y2: item.y1 + lines.length * textLineHeight(item),
  };
}

export function drawText(ctx: CanvasRenderingContext2D, item: AnnotationItem) {
  const style: TextStyle = item.textStyle ?? "box";
  const size = item.fontSize ?? 24;
  const lineHeight = textLineHeight(item);
  const dark = brightness(item.color) < 0.2;
  if (style === "box") {
    const b = getBounds(item);
    ctx.fillStyle = dark ? "rgba(242, 243, 245, 0.94)" : "rgba(11, 11, 13, 0.86)";
    ctx.fillRect(b.left, b.top, b.right - b.left, b.bottom - b.top);
    ctx.strokeStyle = item.color;
    ctx.lineWidth = 1.5;
    ctx.strokeRect(b.left, b.top, b.right - b.left, b.bottom - b.top);
  }
  ctx.font = textFont(item);
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  textLines(item).forEach((line, i) => {
    const y = item.y1 + (i + 0.5) * lineHeight;
    if (style === "outline") {
      ctx.strokeStyle = brightness(item.color) < 0.45 ? "#FFFFFF" : "#000000";
      ctx.lineWidth = Math.max(2, size * 0.18);
      ctx.lineJoin = "round";
      ctx.strokeText(line, item.x1, y);
    }
    ctx.fillStyle = item.color;
    ctx.fillText(line, item.x1, y);
  });
}

const biggestBubble = (imgW: number, imgH: number) => Math.min(imgW, imgH) * 0.45;

export function makeMagnifier(
  base: AnnotationItem,
  from: Point,
  to: Point,
  zoom: number,
  imgW: number,
  imgH: number
): AnnotationItem {
  const radius = clamp(
    Math.max(Math.abs(to.x - from.x), Math.abs(to.y - from.y)) / 2,
    1,
    Math.min(imgW, imgH) / 4
  );
  const x1 = clamp(from.x + (to.x >= from.x ? radius : -radius), radius, imgW - radius);
  const y1 = clamp(from.y + (to.y >= from.y ? radius : -radius), radius, imgH - radius);
  const bubbleRadius = Math.min(radius * zoom, biggestBubble(imgW, imgH));
  const inside = (p: Point) => ({
    x: clamp(p.x, bubbleRadius + 4, imgW - bubbleRadius - 4),
    y: clamp(p.y, bubbleRadius + 4, imgH - bubbleRadius - 4),
  });
  const away = radius + bubbleRadius + Math.max(16, radius * 0.6);
  const slant = away * 0.7;
  const spots = [
    { x: x1 + slant, y: y1 - slant },
    { x: x1 + slant, y: y1 + slant },
    { x: x1 - slant, y: y1 - slant },
    { x: x1 - slant, y: y1 + slant },
    { x: x1 + away, y: y1 },
    { x: x1 - away, y: y1 },
    { x: x1, y: y1 - away },
    { x: x1, y: y1 + away },
  ].map(inside);
  const gap = (p: Point) => Math.hypot(p.x - x1, p.y - y1);
  const spot =
    spots.find((p) => gap(p) >= radius + bubbleRadius + 6) ??
    spots.reduce((a, b) => (gap(b) > gap(a) ? b : a));
  return { ...base, x1, y1, x2: spot.x, y2: spot.y, radius, bubbleRadius };
}

export function magnifierZoom(item: AnnotationItem): number {
  return (item.bubbleRadius ?? 1) / (item.radius ?? 1);
}

export function setMagnifierZoom(
  item: AnnotationItem,
  zoom: number,
  imgW: number,
  imgH: number
): AnnotationItem {
  const bubbleRadius = Math.min((item.radius ?? 1) * zoom, biggestBubble(imgW, imgH));
  return {
    ...item,
    bubbleRadius,
    x2: clamp(item.x2, bubbleRadius + 4, imgW - bubbleRadius - 4),
    y2: clamp(item.y2, bubbleRadius + 4, imgH - bubbleRadius - 4),
  };
}

export function drawMagnifier(
  ctx: CanvasRenderingContext2D,
  source: HTMLCanvasElement,
  item: AnnotationItem
) {
  const r = item.radius ?? 1;
  const big = item.bubbleRadius ?? 1;
  const dist = Math.hypot(item.x2 - item.x1, item.y2 - item.y1);
  const line = Math.max(1.5, item.strokeWidth * 0.75);
  ctx.strokeStyle = item.color;
  ctx.lineCap = "round";

  if (dist > r + big) {
    const angle = Math.atan2(item.y2 - item.y1, item.x2 - item.x1);
    const spread = Math.acos((r - big) / dist);
    ctx.lineWidth = line;
    ctx.beginPath();
    for (const side of [spread, -spread]) {
      const [c, s] = [Math.cos(angle + side), Math.sin(angle + side)];
      ctx.moveTo(item.x1 + r * c, item.y1 + r * s);
      ctx.lineTo(item.x2 + big * c, item.y2 + big * s);
    }
    ctx.stroke();
  }

  const circle = (x: number, y: number, radius: number) => {
    ctx.beginPath();
    ctx.arc(x, y, radius, 0, Math.PI * 2);
  };
  ctx.lineWidth = line;
  circle(item.x1, item.y1, r);
  ctx.stroke();

  ctx.save();
  ctx.shadowColor = "rgba(0, 0, 0, 0.5)";
  ctx.shadowBlur = 18;
  ctx.shadowOffsetY = 5;
  ctx.fillStyle = "#0B0B0D";
  circle(item.x2, item.y2, big);
  ctx.fill();
  ctx.restore();

  ctx.save();
  circle(item.x2, item.y2, big);
  ctx.clip();
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(
    source,
    item.x1 - r,
    item.y1 - r,
    r * 2,
    r * 2,
    item.x2 - big,
    item.y2 - big,
    big * 2,
    big * 2
  );
  ctx.restore();
  ctx.lineWidth = line * 1.6;
  circle(item.x2, item.y2, big);
  ctx.stroke();
}

export function getBounds(item: AnnotationItem): Bounds {
  if (item.tool === "step") {
    const r = stepRadius(item);
    return { left: item.x1 - r, top: item.y1 - r, right: item.x1 + r, bottom: item.y1 + r };
  }
  if (item.tool === "magnify") {
    const r = item.radius ?? 0;
    const big = item.bubbleRadius ?? 0;
    return {
      left: Math.min(item.x1 - r, item.x2 - big),
      top: Math.min(item.y1 - r, item.y2 - big),
      right: Math.max(item.x1 + r, item.x2 + big),
      bottom: Math.max(item.y1 + r, item.y2 + big),
    };
  }
  const [padX, padY] = item.tool === "text" ? [TEXT_PAD_X, TEXT_PAD_Y] : [0, 0];
  return {
    left: Math.min(item.x1, item.x2) - padX,
    top: Math.min(item.y1, item.y2) - padY,
    right: Math.max(item.x1, item.x2) + padX,
    bottom: Math.max(item.y1, item.y2) + padY,
  };
}

function distToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lenSq = dx * dx + dy * dy;
  const t = lenSq < 1e-6 ? 0 : clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / lenSq, 0, 1);
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

const inBubble = (item: AnnotationItem, p: Point, tol: number) =>
  Math.hypot(p.x - item.x2, p.y - item.y2) <= (item.bubbleRadius ?? 0) + tol;

function hit(item: AnnotationItem, p: Point, tol: number): "on" | "inside" | null {
  const near = tol + item.strokeWidth / 2;
  if (item.tool === "line" || item.tool === "arrow") {
    const reach = item.tool === "arrow" ? near + 4 : near;
    const d = distToSegment(p, { x: item.x1, y: item.y1 }, { x: item.x2, y: item.y2 });
    return d <= reach ? "on" : null;
  }
  if (item.tool === "pen") {
    const pts = item.points ?? [];
    return pts.some((b, i) => i > 0 && distToSegment(p, pts[i - 1], b) <= near) ? "on" : null;
  }
  if (item.tool === "step") {
    return Math.hypot(p.x - item.x1, p.y - item.y1) <= stepRadius(item) + tol ? "on" : null;
  }
  if (item.tool === "magnify") {
    const onSource = Math.hypot(p.x - item.x1, p.y - item.y1) <= (item.radius ?? 0) + tol;
    return onSource || inBubble(item, p, tol) ? "on" : null;
  }
  const b = getBounds(item);
  const within = (by: number) =>
    p.x >= b.left - by && p.x <= b.right + by && p.y >= b.top - by && p.y <= b.bottom + by;
  if (!within(near)) return null;
  if (item.tool === "ellipse") {
    const rx = (b.right - b.left) / 2;
    const ry = (b.bottom - b.top) / 2;
    const reach = (by: number) =>
      Math.hypot(
        (p.x - b.left - rx) / Math.max(1, rx + by),
        (p.y - b.top - ry) / Math.max(1, ry + by)
      );
    if (reach(near) > 1) return null;
    return rx > near && ry > near && reach(-near) < 1 ? "inside" : "on";
  }
  if (item.tool === "rect" || item.tool === "spotlight") return within(-near) ? "inside" : "on";
  return "on";
}

export function pickAnnotation(
  items: AnnotationItem[],
  p: Point,
  tol: number
): AnnotationItem | undefined {
  const topFirst = [...items].reverse();
  return (
    topFirst.find((a) => hit(a, p, tol) === "on") ??
    topFirst.find((a) => hit(a, p, tol) === "inside")
  );
}

export function translateAnnotation(item: AnnotationItem, dx: number, dy: number): AnnotationItem {
  return {
    ...item,
    x1: item.x1 + dx,
    y1: item.y1 + dy,
    x2: item.x2 + dx,
    y2: item.y2 + dy,
    points: item.points?.map((pt) => ({ x: pt.x + dx, y: pt.y + dy })),
  };
}

export function dragAnnotation(
  item: AnnotationItem,
  grabbed: Point,
  dx: number,
  dy: number
): AnnotationItem {
  if (item.tool !== "magnify") return translateAnnotation(item, dx, dy);
  return inBubble(item, grabbed, 0)
    ? { ...item, x2: item.x2 + dx, y2: item.y2 + dy }
    : { ...item, x1: item.x1 + dx, y1: item.y1 + dy };
}

export type HandleId =
  | "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w"
  | "start" | "end"
  | "lens" | "bubble";

export interface Handle extends Point {
  id: HandleId;
  cursor: string;
}

const CURSORS: Partial<Record<HandleId, string>> = {
  nw: "nwse-resize",
  se: "nwse-resize",
  ne: "nesw-resize",
  sw: "nesw-resize",
  n: "ns-resize",
  s: "ns-resize",
  e: "ew-resize",
  w: "ew-resize",
};

export function getHandles(item: AnnotationItem): Handle[] {
  if (item.tool === "line" || item.tool === "arrow") {
    return [
      { id: "start", x: item.x1, y: item.y1, cursor: "crosshair" },
      { id: "end", x: item.x2, y: item.y2, cursor: "crosshair" },
    ];
  }
  if (item.tool === "magnify") {
    const a = Math.atan2(item.y2 - item.y1, item.x2 - item.x1);
    const [c, s] = [Math.cos(a), Math.sin(a)];
    const cursor = Math.abs(c) > Math.abs(s) ? "ew-resize" : "ns-resize";
    const r = item.radius ?? 0;
    const big = item.bubbleRadius ?? 0;
    return [
      { id: "lens", x: item.x1 - r * c, y: item.y1 - r * s, cursor },
      { id: "bubble", x: item.x2 + big * c, y: item.y2 + big * s, cursor },
    ];
  }
  const b = getBounds(item);
  const midX = (b.left + b.right) / 2;
  const midY = (b.top + b.bottom) / 2;
  const cornersOnly = item.tool === "text" || item.tool === "step";
  const ids: HandleId[] = cornersOnly
    ? ["nw", "ne", "se", "sw"]
    : ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
  return ids.map((id) => ({
    id,
    x: id.includes("w") ? b.left : id.includes("e") ? b.right : midX,
    y: id.includes("n") ? b.top : id.includes("s") ? b.bottom : midY,
    cursor: CURSORS[id] ?? "default",
  }));
}

const MIN_SHAPE = 4;

export function resizeAnnotation(
  item: AnnotationItem,
  handle: HandleId,
  p: Point,
  shift: boolean,
  imgW: number,
  imgH: number
): AnnotationItem {
  if (handle === "start" || handle === "end") {
    const fixed = handle === "start" ? { x: item.x2, y: item.y2 } : { x: item.x1, y: item.y1 };
    let to = p;
    if (shift) {
      const len = Math.hypot(p.x - fixed.x, p.y - fixed.y);
      const eighth = Math.PI / 4;
      const angle = Math.round(Math.atan2(p.y - fixed.y, p.x - fixed.x) / eighth) * eighth;
      to = { x: fixed.x + Math.cos(angle) * len, y: fixed.y + Math.sin(angle) * len };
    }
    return handle === "start"
      ? { ...item, x1: to.x, y1: to.y }
      : { ...item, x2: to.x, y2: to.y };
  }
  if (handle === "lens") {
    const radius = clamp(
      Math.hypot(p.x - item.x1, p.y - item.y1),
      MIN_LENS_RADIUS,
      Math.min(imgW, imgH) / 4
    );
    return { ...item, radius };
  }
  if (handle === "bubble") {
    const bubbleRadius = clamp(
      Math.hypot(p.x - item.x2, p.y - item.y2),
      12,
      biggestBubble(imgW, imgH)
    );
    return { ...item, bubbleRadius };
  }
  if (item.tool === "step") {
    const away = Math.max(Math.abs(p.x - item.x1), Math.abs(p.y - item.y1));
    return { ...item, radius: clamp(away, 9, 120) };
  }

  const b = getBounds(item);
  if (item.tool === "text") {
    const west = handle.includes("w");
    const north = handle.includes("n");
    const wide = Math.abs(p.x - (west ? b.right : b.left)) / (b.right - b.left);
    const high = Math.abs(p.y - (north ? b.bottom : b.top)) / (b.bottom - b.top);
    const fontSize = Math.round(
      clamp((item.fontSize ?? 24) * Math.max(wide, high), TEXT_MIN_SIZE, TEXT_MAX_SIZE)
    );
    const next = fitText({ ...item, fontSize });
    const dx = west ? item.x2 - next.x2 : 0;
    const dy = north ? item.y2 - next.y2 : 0;
    return translateAnnotation(next, dx, dy);
  }

  let { left, top, right, bottom } = b;
  if (handle.includes("w")) left = p.x;
  if (handle.includes("e")) right = p.x;
  if (handle.includes("n")) top = p.y;
  if (handle.includes("s")) bottom = p.y;
  if (shift && handle.length === 2) {
    const scale = Math.max(
      Math.abs(right - left) / Math.max(1, b.right - b.left),
      Math.abs(bottom - top) / Math.max(1, b.bottom - b.top)
    );
    const w = (b.right - b.left) * scale * (Math.sign(right - left) || 1);
    const h = (b.bottom - b.top) * scale * (Math.sign(bottom - top) || 1);
    if (handle.includes("w")) left = right - w;
    else right = left + w;
    if (handle.includes("n")) top = bottom - h;
    else bottom = top + h;
  }
  if (Math.abs(right - left) < MIN_SHAPE) {
    if (handle.includes("w")) left = right - MIN_SHAPE;
    else right = left + MIN_SHAPE;
  }
  if (Math.abs(bottom - top) < MIN_SHAPE) {
    if (handle.includes("n")) top = bottom - MIN_SHAPE;
    else bottom = top + MIN_SHAPE;
  }
  const mapX = (x: number) =>
    b.right - b.left < 0.5 ? x : left + ((x - b.left) / (b.right - b.left)) * (right - left);
  const mapY = (y: number) =>
    b.bottom - b.top < 0.5 ? y : top + ((y - b.top) / (b.bottom - b.top)) * (bottom - top);
  if (item.tool === "pen") {
    const points = item.points?.map((pt) => ({ x: mapX(pt.x), y: mapY(pt.y) }));
    return { ...item, x1: mapX(b.left), y1: mapY(b.top), x2: mapX(b.right), y2: mapY(b.bottom), points };
  }
  return { ...item, x1: left, y1: top, x2: right, y2: bottom };
}

export function translateAnnotationsForCrop(items: AnnotationItem[], crop: CropBox): AnnotationItem[] {
  return items
    .map((a) => translateAnnotation(a, -crop.x, -crop.y))
    .filter((a) => {
      if (a.tool === "magnify") {
        return a.x1 >= 0 && a.x1 <= crop.width && a.y1 >= 0 && a.y1 <= crop.height;
      }
      const b = getBounds(a);
      return b.right >= 0 && b.left <= crop.width && b.bottom >= 0 && b.top <= crop.height;
    });
}

export function rotateAnnotations90Cw(items: AnnotationItem[], srcHeight: number): AnnotationItem[] {
  return items.map((a) => {
    const turned = {
      ...a,
      x1: srcHeight - a.y1,
      y1: a.x1,
      x2: srcHeight - a.y2,
      y2: a.x2,
      points: a.points?.map((pt) => ({ x: srcHeight - pt.y, y: pt.x })),
    };
    if (a.tool !== "text") return turned;
    const w = a.x2 - a.x1;
    const h = a.y2 - a.y1;
    const x1 = (turned.x1 + turned.x2 - w) / 2;
    const y1 = (turned.y1 + turned.y2 - h) / 2;
    return { ...turned, x1, y1, x2: x1 + w, y2: y1 + h };
  });
}

export function isTyping(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el?.tagName) return false;
  if (el.tagName === "INPUT") return (el as HTMLInputElement).type !== "range";
  return el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable;
}
