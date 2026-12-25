export const BLUR_DEFAULT_STRENGTH = 24;
export const BLUR_MIN_STRENGTH = 12;
export const BLUR_MAX_STRENGTH = 64;

export function applyPixelateToCtx(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  blockSize: number
) {
  const rx = Math.max(0, Math.floor(x));
  const ry = Math.max(0, Math.floor(y));
  const rw = Math.min(ctx.canvas.width, Math.ceil(x + w)) - rx;
  const rh = Math.min(ctx.canvas.height, Math.ceil(y + h)) - ry;
  if (rw <= 0 || rh <= 0) return;

  const imgData = ctx.getImageData(rx, ry, rw, rh);
  const data = imgData.data;
  const step = Math.max(4, Math.min(48, Math.round(blockSize)));

  for (let by = 0; by < rh; by += step) {
    for (let bx = 0; bx < rw; bx += step) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      let count = 0;
      const yEnd = Math.min(rh, by + step);
      const xEnd = Math.min(rw, bx + step);
      for (let py = by; py < yEnd; py++) {
        for (let px = bx; px < xEnd; px++) {
          const i = (py * rw + px) * 4;
          r += data[i];
          g += data[i + 1];
          b += data[i + 2];
          a += data[i + 3];
          count++;
        }
      }
      if (count > 0) {
        const ar = Math.round(r / count);
        const ag = Math.round(g / count);
        const ab = Math.round(b / count);
        const aa = Math.round(a / count);
        for (let py = by; py < yEnd; py++) {
          for (let px = bx; px < xEnd; px++) {
            const i = (py * rw + px) * 4;
            data[i] = ar;
            data[i + 1] = ag;
            data[i + 2] = ab;
            data[i + 3] = aa;
          }
        }
      }
    }
  }
  ctx.putImageData(imgData, rx, ry);
}

function blockAverage(
  src: Float32Array,
  w: number,
  h: number,
  block: number
): Float32Array {
  const out = new Float32Array(src.length);
  for (let by = 0; by < h; by += block) {
    const yEnd = Math.min(h, by + block);
    for (let bx = 0; bx < w; bx += block) {
      const xEnd = Math.min(w, bx + block);
      let r = 0;
      let g = 0;
      let b = 0;
      let n = 0;
      for (let y = by; y < yEnd; y++) {
        for (let x = bx; x < xEnd; x++) {
          const i = (y * w + x) * 3;
          r += src[i];
          g += src[i + 1];
          b += src[i + 2];
          n++;
        }
      }
      r /= n;
      g /= n;
      b /= n;
      for (let y = by; y < yEnd; y++) {
        for (let x = bx; x < xEnd; x++) {
          const i = (y * w + x) * 3;
          out[i] = r;
          out[i + 1] = g;
          out[i + 2] = b;
        }
      }
    }
  }
  return out;
}

function boxBlurPass(
  src: Float32Array,
  w: number,
  h: number,
  radius: number,
  horizontal: boolean
): Float32Array {
  const out = new Float32Array(src.length);
  const lines = horizontal ? h : w;
  const len = horizontal ? w : h;
  const stride = horizontal ? 3 : w * 3;
  const lineStride = horizontal ? w * 3 : 3;
  const win = radius * 2 + 1;
  for (let l = 0; l < lines; l++) {
    const base = l * lineStride;
    for (let c = 0; c < 3; c++) {
      let sum = 0;
      for (let k = -radius; k <= radius; k++) {
        const kk = Math.max(0, Math.min(len - 1, k));
        sum += src[base + kk * stride + c];
      }
      for (let i = 0; i < len; i++) {
        out[base + i * stride + c] = sum / win;
        const addIdx = Math.min(len - 1, i + radius + 1);
        const subIdx = Math.max(0, i - radius);
        sum += src[base + addIdx * stride + c] - src[base + subIdx * stride + c];
      }
    }
  }
  return out;
}

export function applyBlurToCtx(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  strength: number
) {
  const rx = Math.max(0, Math.floor(x));
  const ry = Math.max(0, Math.floor(y));
  const rw = Math.min(ctx.canvas.width, Math.ceil(x + w)) - rx;
  const rh = Math.min(ctx.canvas.height, Math.ceil(y + h)) - ry;
  if (rw <= 0 || rh <= 0) return;

  const s = Math.max(
    BLUR_MIN_STRENGTH,
    Math.min(BLUR_MAX_STRENGTH, Math.round(Number.isFinite(strength) ? strength : BLUR_DEFAULT_STRENGTH))
  );

  const imgData = ctx.getImageData(rx, ry, rw, rh);
  const data = imgData.data;
  const n = rw * rh;
  const rgb = new Float32Array(n * 3);
  for (let p = 0; p < n; p++) {
    rgb[p * 3] = data[p * 4];
    rgb[p * 3 + 1] = data[p * 4 + 1];
    rgb[p * 3 + 2] = data[p * 4 + 2];
  }

  const block = Math.max(16, Math.round(s * 0.75));
  let buf = blockAverage(rgb, rw, rh, block);

  const radius = Math.max(3, Math.round(s * 1.5));
  for (let pass = 0; pass < 3; pass++) {
    buf = boxBlurPass(buf, rw, rh, radius, true);
    buf = boxBlurPass(buf, rw, rh, radius, false);
  }

  for (let p = 0; p < n; p++) {
    data[p * 4] = Math.round(buf[p * 3]);
    data[p * 4 + 1] = Math.round(buf[p * 3 + 1]);
    data[p * 4 + 2] = Math.round(buf[p * 3 + 2]);
    data[p * 4 + 3] = 255;
  }
  ctx.putImageData(imgData, rx, ry);
}

export function applyBlackoutToCtx(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number
) {
  const rx = Math.max(0, Math.floor(x));
  const ry = Math.max(0, Math.floor(y));
  const rw = Math.min(ctx.canvas.width, Math.ceil(x + w)) - rx;
  const rh = Math.min(ctx.canvas.height, Math.ceil(y + h)) - ry;
  if (rw <= 0 || rh <= 0) return;

  ctx.save();
  ctx.globalAlpha = 1;
  ctx.fillStyle = "#08080A";
  ctx.fillRect(rx, ry, rw, rh);
  ctx.restore();
}
