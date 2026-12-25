import type { AnnotationItem, CropBox, StudioFrameConfig } from "../types/snapclip";
import { brightness, drawMagnifier, drawText, stepRadius } from "./annotations";
import { applyBlackoutToCtx, applyBlurToCtx, applyPixelateToCtx, BLUR_DEFAULT_STRENGTH } from "./redaction";
import { applyStudioFrameToCanvas } from "./studioFrame";

function drawSpotlightOverlay(
  ctx: CanvasRenderingContext2D,
  spotlights: AnnotationItem[]
) {
  const valid = spotlights.filter(
    (s) => Math.abs(s.x2 - s.x1) >= 2 && Math.abs(s.y2 - s.y1) >= 2
  );
  if (valid.length === 0) return;

  const w = ctx.canvas.width;
  const h = ctx.canvas.height;
  const mask = document.createElement("canvas");
  mask.width = w;
  mask.height = h;
  const mctx = mask.getContext("2d");
  if (mctx) {
    mctx.fillStyle = "rgba(0, 0, 0, 0.58)";
    mctx.fillRect(0, 0, w, h);
    mctx.globalCompositeOperation = "destination-out";
    mctx.fillStyle = "#000000";
    for (const s of valid) {
      const sx = Math.min(s.x1, s.x2);
      const sy = Math.min(s.y1, s.y2);
      const sw = Math.abs(s.x2 - s.x1);
      const sh = Math.abs(s.y2 - s.y1);
      mctx.fillRect(sx, sy, sw, sh);
    }
    ctx.save();
    ctx.drawImage(mask, 0, 0);
    ctx.restore();
  }

  for (const s of valid) {
    const sx = Math.min(s.x1, s.x2);
    const sy = Math.min(s.y1, s.y2);
    const sw = Math.abs(s.x2 - s.x1);
    const sh = Math.abs(s.y2 - s.y1);
    ctx.save();
    ctx.strokeStyle = "rgba(226, 232, 240, 0.72)";
    ctx.lineWidth = 1;
    ctx.strokeRect(sx + 0.5, sy + 0.5, Math.max(0, sw - 1), Math.max(0, sh - 1));
    ctx.restore();
  }
}

export function drawAnnotationsOnContext(
  ctx: CanvasRenderingContext2D,
  annotations: AnnotationItem[]
) {
  for (const item of annotations) {
    if (item.tool !== "blur") continue;
    const x = Math.min(item.x1, item.x2);
    const y = Math.min(item.y1, item.y2);
    const w = Math.abs(item.x2 - item.x1);
    const h = Math.abs(item.y2 - item.y1);

    ctx.save();
    const strength = item.blurStrength ?? BLUR_DEFAULT_STRENGTH;
    if (item.redactionMode === "blackout") {
      applyBlackoutToCtx(ctx, x, y, w, h);
    } else if (item.redactionMode === "pixelate") {
      applyPixelateToCtx(ctx, x, y, w, h, strength);
    } else {
      applyBlurToCtx(ctx, x, y, w, h, strength);
    }
    ctx.restore();
  }

  let covered: HTMLCanvasElement | null = null;
  if (annotations.some((a) => a.tool === "magnify")) {
    covered = document.createElement("canvas");
    covered.width = ctx.canvas.width;
    covered.height = ctx.canvas.height;
    covered.getContext("2d", { willReadFrequently: true })?.drawImage(ctx.canvas, 0, 0);
  }

  const spotlights = annotations.filter((a) => a.tool === "spotlight");
  if (spotlights.length > 0) {
    drawSpotlightOverlay(ctx, spotlights);
  }

  for (const item of annotations) {
    if (item.tool === "blur" || item.tool === "spotlight") continue;
    const x = Math.min(item.x1, item.x2);
    const y = Math.min(item.y1, item.y2);
    const w = Math.abs(item.x2 - item.x1);
    const h = Math.abs(item.y2 - item.y1);

    ctx.save();
    if (item.tool === "rect") {
      ctx.strokeStyle = item.color;
      ctx.lineWidth = item.strokeWidth;
      ctx.lineJoin = "round";
      ctx.strokeRect(x, y, w, h);
    } else if (item.tool === "ellipse") {
      ctx.strokeStyle = item.color;
      ctx.lineWidth = item.strokeWidth;
      ctx.beginPath();
      ctx.ellipse(
        x + w / 2,
        y + h / 2,
        Math.max(0.5, w / 2),
        Math.max(0.5, h / 2),
        0,
        0,
        Math.PI * 2
      );
      ctx.stroke();
    } else if (item.tool === "line") {
      ctx.strokeStyle = item.color;
      ctx.lineWidth = item.strokeWidth;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(item.x1, item.y1);
      ctx.lineTo(item.x2, item.y2);
      ctx.stroke();
    } else if (item.tool === "pen") {
      const pts =
        item.points && item.points.length >= 2
          ? item.points
          : [
              { x: item.x1, y: item.y1 },
              { x: item.x2, y: item.y2 },
            ];
      ctx.strokeStyle = item.color;
      ctx.lineWidth = item.strokeWidth;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.beginPath();
      ctx.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length - 1; i++) {
        const midX = (pts[i].x + pts[i + 1].x) / 2;
        const midY = (pts[i].y + pts[i + 1].y) / 2;
        ctx.quadraticCurveTo(pts[i].x, pts[i].y, midX, midY);
      }
      const last = pts[pts.length - 1];
      ctx.lineTo(last.x, last.y);
      ctx.stroke();
    } else if (item.tool === "highlight") {
      ctx.fillStyle = item.color;
      ctx.globalAlpha = 0.32;
      ctx.fillRect(x, y, w, h);
    } else if (item.tool === "arrow") {
      const dx = item.x2 - item.x1;
      const dy = item.y2 - item.y1;
      const angle = Math.atan2(dy, dx);
      const headLen = 12 + item.strokeWidth * 2.2;

      ctx.strokeStyle = item.color;
      ctx.fillStyle = item.color;
      ctx.lineWidth = item.strokeWidth;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(item.x1, item.y1);
      ctx.lineTo(
        item.x2 - Math.cos(angle) * (headLen * 0.65),
        item.y2 - Math.sin(angle) * (headLen * 0.65)
      );
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(item.x2, item.y2);
      ctx.lineTo(
        item.x2 - headLen * Math.cos(angle - Math.PI / 6),
        item.y2 - headLen * Math.sin(angle - Math.PI / 6)
      );
      ctx.lineTo(
        item.x2 - headLen * Math.cos(angle + Math.PI / 6),
        item.y2 - headLen * Math.sin(angle + Math.PI / 6)
      );
      ctx.closePath();
      ctx.fill();
    } else if (item.tool === "step") {
      const r = stepRadius(item);
      ctx.beginPath();
      ctx.arc(item.x1, item.y1, r, 0, Math.PI * 2);
      ctx.fillStyle = item.color;
      ctx.fill();
      ctx.strokeStyle = "#0B0B0D";
      ctx.lineWidth = 2;
      ctx.stroke();

      ctx.fillStyle = brightness(item.color) > 0.6 ? "#0B0B0D" : "#F2F3F5";
      ctx.font = `700 ${Math.round(r * 0.8)}px Inter, system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(item.stepNumber ?? 1), item.x1, item.y1 + 0.5);
    } else if (item.tool === "text") {
      drawText(ctx, item);
    } else if (item.tool === "magnify" && covered) {
      drawMagnifier(ctx, covered, item);
    }

    ctx.restore();
  }
}

export const MIN_CROP_SIZE = 4;

export function clampCropBox(
  crop: CropBox | null | undefined,
  imgW: number,
  imgH: number
): CropBox | null {
  if (!crop || imgW < MIN_CROP_SIZE || imgH < MIN_CROP_SIZE) return null;
  const x1 = Math.max(0, Math.min(imgW, Math.round(crop.x)));
  const y1 = Math.max(0, Math.min(imgH, Math.round(crop.y)));
  const x2 = Math.max(0, Math.min(imgW, Math.round(crop.x + crop.width)));
  const y2 = Math.max(0, Math.min(imgH, Math.round(crop.y + crop.height)));
  const width = x2 - x1;
  const height = y2 - y1;
  if (width < MIN_CROP_SIZE || height < MIN_CROP_SIZE) return null;
  return { x: x1, y: y1, width, height };
}

export function cropBaseImage(
  baseImage: HTMLImageElement,
  cropBox: CropBox
): { dataUrl: string; width: number; height: number; crop: CropBox } | null {
  const srcW = baseImage.naturalWidth || baseImage.width;
  const srcH = baseImage.naturalHeight || baseImage.height;
  const clamped = clampCropBox(cropBox, srcW, srcH);
  if (!clamped) return null;

  const out = document.createElement("canvas");
  out.width = clamped.width;
  out.height = clamped.height;
  const ctx = out.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");
  ctx.drawImage(
    baseImage,
    clamped.x,
    clamped.y,
    clamped.width,
    clamped.height,
    0,
    0,
    clamped.width,
    clamped.height
  );

  return {
    dataUrl: out.toDataURL("image/png"),
    width: clamped.width,
    height: clamped.height,
    crop: clamped,
  };
}

export function rotateImage90Cw(
  baseImage: HTMLImageElement
): { dataUrl: string; width: number; height: number } {
  const srcW = baseImage.naturalWidth || baseImage.width;
  const srcH = baseImage.naturalHeight || baseImage.height;
  const out = document.createElement("canvas");
  out.width = srcH;
  out.height = srcW;
  const ctx = out.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");

  ctx.translate(srcH, 0);
  ctx.rotate(Math.PI / 2);
  ctx.drawImage(baseImage, 0, 0, srcW, srcH);

  return {
    dataUrl: out.toDataURL("image/png"),
    width: out.width,
    height: out.height,
  };
}

export async function renderFlattenedPng(
  baseImage: HTMLImageElement,
  annotations: AnnotationItem[],
  cropBox?: CropBox | null,
  frameConfig?: StudioFrameConfig | null
): Promise<{ dataUrl: string; width: number; height: number }> {
  const full = document.createElement("canvas");
  full.width = baseImage.naturalWidth || baseImage.width;
  full.height = baseImage.naturalHeight || baseImage.height;
  const fctx = full.getContext("2d", { willReadFrequently: true });
  if (!fctx) throw new Error("Canvas 2D context unavailable");

  fctx.drawImage(baseImage, 0, 0, full.width, full.height);
  drawAnnotationsOnContext(fctx, annotations);

  let working = full;
  const clampedCrop = clampCropBox(cropBox, full.width, full.height);
  if (clampedCrop) {
    const cropped = document.createElement("canvas");
    cropped.width = clampedCrop.width;
    cropped.height = clampedCrop.height;
    const cctx = cropped.getContext("2d");
    if (!cctx) throw new Error("Canvas 2D context unavailable");
    cctx.drawImage(
      full,
      clampedCrop.x,
      clampedCrop.y,
      clampedCrop.width,
      clampedCrop.height,
      0,
      0,
      clampedCrop.width,
      clampedCrop.height
    );
    working = cropped;
  }

  const finalCanvas =
    frameConfig && frameConfig.enabled
      ? applyStudioFrameToCanvas(working, frameConfig)
      : working;

  return {
    dataUrl: finalCanvas.toDataURL("image/png"),
    width: finalCanvas.width,
    height: finalCanvas.height,
  };
}
