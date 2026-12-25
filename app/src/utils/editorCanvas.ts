import type { AnnotationItem, CropBox } from "../types/snapclip";
import { MIN_CROP_SIZE, drawAnnotationsOnContext } from "./canvasExport";

export function isUsableCrop(crop: CropBox | null): crop is CropBox {
  return crop !== null && crop.width >= MIN_CROP_SIZE && crop.height >= MIN_CROP_SIZE;
}

export function drawDraft(ctx: CanvasRenderingContext2D, picture: HTMLCanvasElement, draft: AnnotationItem) {
  if (draft.tool === "blur" && draft.redactionMode !== "blackout") {
    const rx = Math.max(0, Math.floor(Math.min(draft.x1, draft.x2)));
    const ry = Math.max(0, Math.floor(Math.min(draft.y1, draft.y2)));
    const rw = Math.min(ctx.canvas.width - rx, Math.ceil(Math.abs(draft.x2 - draft.x1)));
    const rh = Math.min(ctx.canvas.height - ry, Math.ceil(Math.abs(draft.y2 - draft.y1)));
    if (rw > 1 && rh > 1) {
      const scratch = document.createElement("canvas");
      scratch.width = rw;
      scratch.height = rh;
      const sctx = scratch.getContext("2d", { willReadFrequently: true });
      if (sctx) {
        sctx.drawImage(picture, rx, ry, rw, rh, 0, 0, rw, rh);
        drawAnnotationsOnContext(sctx, [{ ...draft, x1: 0, y1: 0, x2: rw, y2: rh }]);
        ctx.drawImage(scratch, rx, ry);
      }
    }
  } else if (draft.tool !== "magnify") {
    drawAnnotationsOnContext(ctx, [draft]);
  }
}

export function drawCropShade(ctx: CanvasRenderingContext2D, crop: CropBox, zoom: number) {
  const { width, height } = ctx.canvas;
  const cx = Math.max(0, Math.min(width, crop.x));
  const cy = Math.max(0, Math.min(height, crop.y));
  const cw = Math.max(0, Math.min(width - cx, crop.width));
  const ch = Math.max(0, Math.min(height - cy, crop.height));

  ctx.save();
  ctx.fillStyle = "rgba(8, 8, 10, 0.58)";
  ctx.fillRect(0, 0, width, cy);
  ctx.fillRect(0, cy + ch, width, height - (cy + ch));
  ctx.fillRect(0, cy, cx, ch);
  ctx.fillRect(cx + cw, cy, width - (cx + cw), ch);

  if (cw >= 36 && ch >= 36) {
    ctx.strokeStyle = "rgba(226, 232, 240, 0.22)";
    ctx.lineWidth = Math.max(1, 1 / zoom);
    ctx.beginPath();
    ctx.moveTo(cx + cw / 3, cy);
    ctx.lineTo(cx + cw / 3, cy + ch);
    ctx.moveTo(cx + (cw * 2) / 3, cy);
    ctx.lineTo(cx + (cw * 2) / 3, cy + ch);
    ctx.moveTo(cx, cy + ch / 3);
    ctx.lineTo(cx + cw, cy + ch / 3);
    ctx.moveTo(cx, cy + (ch * 2) / 3);
    ctx.lineTo(cx + cw, cy + (ch * 2) / 3);
    ctx.stroke();
  }

  ctx.strokeStyle = "#E2E8F0";
  ctx.lineWidth = Math.max(1.5, 2 / zoom);
  ctx.setLineDash([Math.max(4, 6 / zoom), Math.max(3, 4 / zoom)]);
  ctx.strokeRect(cx, cy, cw, ch);
  ctx.restore();
}
