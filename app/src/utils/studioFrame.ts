import { FRAME_PADDING_PX, type StudioFrameConfig } from "../types/snapclip";

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
  ctx.lineTo(x + radius, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
  ctx.lineTo(x, y + radius);
  ctx.quadraticCurveTo(x, y, x + radius, y);
  ctx.closePath();
}

function paintStudioBackdrop(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  backdrop: StudioFrameConfig["backdrop"]
) {
  if (backdrop === "transparent") return;

  const base = ctx.createLinearGradient(0, 0, width, height);
  if (backdrop === "charcoal") {
    base.addColorStop(0, "#16161B");
    base.addColorStop(1, "#0E0E12");
  } else if (backdrop === "obsidian-mesh") {
    base.addColorStop(0, "#181920");
    base.addColorStop(1, "#0B0B0F");
  } else if (backdrop === "ember-glow") {
    base.addColorStop(0, "#1D1517");
    base.addColorStop(1, "#0E0B0D");
  } else {
    base.addColorStop(0, "#131B22");
    base.addColorStop(1, "#0B1015");
  }
  ctx.fillStyle = base;
  ctx.fillRect(0, 0, width, height);

  if (backdrop === "obsidian-mesh") {
    const g1 = ctx.createRadialGradient(width * 0.18, height * 0.18, 0, width * 0.18, height * 0.18, Math.max(width, height) * 0.58);
    g1.addColorStop(0, "rgba(226, 232, 240, 0.18)");
    g1.addColorStop(1, "rgba(226, 232, 240, 0)");
    ctx.fillStyle = g1;
    ctx.fillRect(0, 0, width, height);
  } else if (backdrop === "ember-glow") {
    const g1 = ctx.createRadialGradient(width * 0.22, height * 0.2, 0, width * 0.22, height * 0.2, Math.max(width, height) * 0.56);
    g1.addColorStop(0, "rgba(249, 115, 22, 0.30)");
    g1.addColorStop(1, "rgba(249, 115, 22, 0)");
    ctx.fillStyle = g1;
    ctx.fillRect(0, 0, width, height);
    const g2 = ctx.createRadialGradient(width * 0.82, height * 0.82, 0, width * 0.82, height * 0.82, Math.max(width, height) * 0.58);
    g2.addColorStop(0, "rgba(220, 38, 38, 0.22)");
    g2.addColorStop(1, "rgba(220, 38, 38, 0)");
    ctx.fillStyle = g2;
    ctx.fillRect(0, 0, width, height);
  } else if (backdrop === "nordic-slate") {
    const g1 = ctx.createRadialGradient(width * 0.2, height * 0.22, 0, width * 0.2, height * 0.22, Math.max(width, height) * 0.56);
    g1.addColorStop(0, "rgba(56, 189, 248, 0.24)");
    g1.addColorStop(1, "rgba(56, 189, 248, 0)");
    ctx.fillStyle = g1;
    ctx.fillRect(0, 0, width, height);
    const g2 = ctx.createRadialGradient(width * 0.8, height * 0.8, 0, width * 0.8, height * 0.8, Math.max(width, height) * 0.58);
    g2.addColorStop(0, "rgba(16, 185, 129, 0.18)");
    g2.addColorStop(1, "rgba(16, 185, 129, 0)");
    ctx.fillStyle = g2;
    ctx.fillRect(0, 0, width, height);
  }
}

export function applyStudioFrameToCanvas(
  source: HTMLCanvasElement,
  frame: StudioFrameConfig
): HTMLCanvasElement {
  if (!frame.enabled) return source;
  const pad = FRAME_PADDING_PX[frame.padding];
  const out = document.createElement("canvas");
  out.width = source.width + pad * 2;
  out.height = source.height + pad * 2;
  const ctx = out.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");

  paintStudioBackdrop(ctx, out.width, out.height, frame.backdrop);

  if (frame.shadow) {
    ctx.save();
    ctx.shadowColor = "rgba(0, 0, 0, 0.62)";
    ctx.shadowBlur = Math.max(24, Math.round(pad * 0.75));
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = Math.max(10, Math.round(pad * 0.28));
    drawRoundedRectPath(ctx, pad, pad, source.width, source.height, frame.radius);
    ctx.fillStyle = "#08080A";
    ctx.fill();
    ctx.restore();
  }

  ctx.save();
  drawRoundedRectPath(ctx, pad, pad, source.width, source.height, frame.radius);
  ctx.clip();
  ctx.drawImage(source, pad, pad);
  ctx.restore();

  ctx.save();
  drawRoundedRectPath(ctx, pad + 0.5, pad + 0.5, source.width - 1, source.height - 1, frame.radius);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.12)";
  ctx.lineWidth = 1;
  ctx.stroke();
  ctx.restore();

  return out;
}
