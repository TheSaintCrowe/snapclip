use image::{ImageBuffer, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RedactionKind {
    Blur,
    Pixelate,
    Blackout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub kind: RedactionKind,
    pub strength: u32,
}

pub fn apply_destructive_redactions(img: &mut RgbaImage, regions: &[RedactionRegion]) {
    let img_w = img.width();
    let img_h = img.height();
    if img_w == 0 || img_h == 0 {
        return;
    }

    for region in regions {
        if region.width == 0 || region.height == 0 || region.x >= img_w || region.y >= img_h {
            continue;
        }
        let x0 = region.x;
        let y0 = region.y;
        let x1 = region.x.saturating_add(region.width).min(img_w);
        let y1 = region.y.saturating_add(region.height).min(img_h);
        let strength = match region.kind {
            RedactionKind::Blur => region.strength.clamp(BLUR_MIN_STRENGTH, BLUR_MAX_STRENGTH),
            RedactionKind::Pixelate => region.strength.clamp(4, 48),
            RedactionKind::Blackout => 0,
        };

        match region.kind {
            RedactionKind::Pixelate => apply_block_pixelate(img, x0, y0, x1, y1, strength),
            RedactionKind::Blur => apply_destructive_blur(img, x0, y0, x1, y1, strength),
            RedactionKind::Blackout => apply_blackout(img, x0, y0, x1, y1),
        }
    }
}

pub const BLACKOUT_RGBA: Rgba<u8> = Rgba([8, 8, 10, 255]);

fn apply_blackout(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) {
    for y in y0..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, BLACKOUT_RGBA);
        }
    }
}

#[allow(clippy::manual_checked_ops)]
fn apply_block_pixelate(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, block: u32) {
    let mut by = y0;
    while by < y1 {
        let by_end = (by + block).min(y1);
        let mut bx = x0;
        while bx < x1 {
            let bx_end = (bx + block).min(x1);
            let mut r_sum: u64 = 0;
            let mut g_sum: u64 = 0;
            let mut b_sum: u64 = 0;
            let mut a_sum: u64 = 0;
            let mut count: u64 = 0;

            for y in by..by_end {
                for x in bx..bx_end {
                    let p = img.get_pixel(x, y).0;
                    r_sum += p[0] as u64;
                    g_sum += p[1] as u64;
                    b_sum += p[2] as u64;
                    a_sum += p[3] as u64;
                    count += 1;
                }
            }
            if count > 0 {
                let avg = Rgba([
                    (r_sum / count) as u8,
                    (g_sum / count) as u8,
                    (b_sum / count) as u8,
                    (a_sum / count) as u8,
                ]);
                for y in by..by_end {
                    for x in bx..bx_end {
                        img.put_pixel(x, y, avg);
                    }
                }
            }
            bx = bx_end;
        }
        by = by_end;
    }
}

pub const BLUR_DEFAULT_STRENGTH: u32 = 24;
pub const BLUR_MIN_STRENGTH: u32 = 8;
pub const BLUR_MAX_STRENGTH: u32 = 80;

fn block_average(buf: &mut [[f32; 3]], rw: usize, rh: usize, block: usize) {
    let block = block.max(1);
    let mut by = 0;
    while by < rh {
        let ye = (by + block).min(rh);
        let mut bx = 0;
        while bx < rw {
            let xe = (bx + block).min(rw);
            let mut sum = [0f32; 3];
            let mut n = 0f32;
            for y in by..ye {
                for x in bx..xe {
                    let p = buf[y * rw + x];
                    sum[0] += p[0];
                    sum[1] += p[1];
                    sum[2] += p[2];
                    n += 1.0;
                }
            }
            let avg = [sum[0] / n, sum[1] / n, sum[2] / n];
            for y in by..ye {
                for x in bx..xe {
                    buf[y * rw + x] = avg;
                }
            }
            bx = xe;
        }
        by = ye;
    }
}

fn box_blur_pass(src: &[[f32; 3]], rw: usize, rh: usize, radius: usize, horizontal: bool) -> Vec<[f32; 3]> {
    let mut out = vec![[0f32; 3]; rw * rh];
    let (lines, len) = if horizontal { (rh, rw) } else { (rw, rh) };
    let (stride, line_stride) = if horizontal { (1usize, rw) } else { (rw, 1usize) };
    let win = (radius * 2 + 1) as f32;
    for l in 0..lines {
        let base = l * line_stride;
        for c in 0..3 {
            let at = |i: usize| src[base + i * stride][c];
            let mut sum = 0f32;
            for k in 0..=(radius * 2) {
                let kk = k.saturating_sub(radius).min(len - 1);
                sum += at(kk);
            }
            for i in 0..len {
                out[base + i * stride][c] = sum / win;
                let add = (i + radius + 1).min(len - 1);
                let sub = i.saturating_sub(radius);
                sum += at(add) - at(sub);
            }
        }
    }
    out
}

fn apply_destructive_blur(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, strength: u32) {
    let rw = (x1 - x0) as usize;
    let rh = (y1 - y0) as usize;
    if rw == 0 || rh == 0 {
        return;
    }

    let mut buf: Vec<[f32; 3]> = Vec::with_capacity(rw * rh);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y).0;
            buf.push([p[0] as f32, p[1] as f32, p[2] as f32]);
        }
    }

    let s = (strength.clamp(BLUR_MIN_STRENGTH, BLUR_MAX_STRENGTH) as usize).max(12);
    let block = 16.max((s as f32 * 0.75).round() as usize);
    block_average(&mut buf, rw, rh, block);

    let radius = 3.max((s as f32 * 1.5).round() as usize);
    for _ in 0..3 {
        buf = box_blur_pass(&buf, rw, rh, radius, true);
        buf = box_blur_pass(&buf, rw, rh, radius, false);
    }

    for y in 0..rh {
        for x in 0..rw {
            let p = buf[y * rw + x];
            img.put_pixel(
                x0 + x as u32,
                y0 + y as u32,
                Rgba([
                    p[0].round().clamp(0.0, 255.0) as u8,
                    p[1].round().clamp(0.0, 255.0) as u8,
                    p[2].round().clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
}

pub fn encode_rgba_to_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).map_err(|e| format!("PNG encoding failed: {}", e))?;
    Ok(out.into_inner())
}

pub fn decode_png_to_rgba(png_bytes: &[u8]) -> Result<RgbaImage, String> {
    let dyn_img = image::load_from_memory_with_format(png_bytes, ImageFormat::Png)
        .map_err(|e| format!("PNG decoding failed: {}", e))?;
    Ok(dyn_img.to_rgba8())
}

pub fn create_rgba_image(width: u32, height: u32, raw: Vec<u8>) -> Result<RgbaImage, String> {
    ImageBuffer::from_raw(width, height, raw).ok_or_else(|| "Invalid RGBA buffer dimensions".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_checkerboard(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let bright = ((x / 2) + (y / 2)) % 2 == 0;
                let v = if bright { 250u8 } else { 10u8 };
                img.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        img
    }

    #[test]
    fn destructive_pixelate_permanently_alters_pixels_and_preserves_outside() {
        let original = make_checkerboard(64, 64);
        let mut redacted = original.clone();

        apply_destructive_redactions(
            &mut redacted,
            &[RedactionRegion {
                x: 8,
                y: 8,
                width: 32,
                height: 32,
                kind: RedactionKind::Pixelate,
                strength: 16,
            }],
        );

        let mut inside_diffs = 0usize;
        for y in 8..40 {
            for x in 8..40 {
                let p = redacted.get_pixel(x, y).0[0];
                assert!((110..=150).contains(&p), "expected averaged pixel, got {}", p);
                if redacted.get_pixel(x, y) != original.get_pixel(x, y) {
                    inside_diffs += 1;
                }
            }
        }
        assert_eq!(inside_diffs, 32 * 32);

        assert_eq!(redacted.get_pixel(0, 0), original.get_pixel(0, 0));
        assert_eq!(redacted.get_pixel(60, 60), original.get_pixel(60, 60));

        let png = encode_rgba_to_png(&redacted).unwrap();
        let decoded = decode_png_to_rgba(&png).unwrap();
        assert_eq!(decoded.get_pixel(16, 16), redacted.get_pixel(16, 16));
    }

    #[test]
    fn destructive_blur_destroys_high_frequency_pattern() {
        let original = make_checkerboard(64, 64);
        let mut redacted = original.clone();

        apply_destructive_redactions(
            &mut redacted,
            &[RedactionRegion {
                x: 10,
                y: 10,
                width: 40,
                height: 40,
                kind: RedactionKind::Blur,
                strength: 10,
            }],
        );

        let center = redacted.get_pixel(30, 30).0[0];
        assert!(
            (100..=160).contains(&center),
            "blur should smooth checkerboard near mid-gray, got {}",
            center
        );
        assert_ne!(redacted.get_pixel(30, 30), original.get_pixel(30, 30));
    }

    #[test]
    fn destructive_blur_obliterates_14px_monospace_bars_at_default_strength() {
        let w = 256u32;
        let h = 128u32;
        let mut original = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let bright = (x / 14) % 2 == 0;
                let v = if bright { 255u8 } else { 0u8 };
                original.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }

        let mut redacted = original.clone();
        let rx = 32u32;
        let ry = 24u32;
        let rw = 192u32;
        let rh = 80u32;

        apply_destructive_redactions(
            &mut redacted,
            &[RedactionRegion {
                x: rx,
                y: ry,
                width: rw,
                height: rh,
                kind: RedactionKind::Blur,
                strength: BLUR_DEFAULT_STRENGTH,
            }],
        );

        let mut min_lum = 255u8;
        let mut max_lum = 0u8;
        for y in (ry + 12)..(ry + rh - 12) {
            for x in (rx + 40)..(rx + rw - 40) {
                let px = redacted.get_pixel(x, y).0;
                assert_eq!(px[3], 255, "redacted pixels must be 100% opaque (zero alpha bleed)");
                min_lum = min_lum.min(px[0]);
                max_lum = max_lum.max(px[0]);
            }
        }
        let interior_contrast = max_lum.saturating_sub(min_lum);
        assert!(
            interior_contrast < 30,
            "14px high-contrast bars must be obliterated in interior at default strength ({}); got contrast {} (min={}, max={})",
            BLUR_DEFAULT_STRENGTH,
            interior_contrast,
            min_lum,
            max_lum
        );

        let mut max_local_bar_diff = 0u8;
        for y in ry..(ry + rh) {
            for x in rx..(rx + rw - 14) {
                let a = redacted.get_pixel(x, y).0[0];
                let b = redacted.get_pixel(x + 14, y).0[0];
                max_local_bar_diff = max_local_bar_diff.max(a.abs_diff(b));
            }
        }
        assert!(
            max_local_bar_diff < 18,
            "local 14px bar contrast must be obliterated across entire rect (originally 255), got {}",
            max_local_bar_diff
        );

        for y in ry..(ry + rh) {
            for x in rx..(rx + rw) {
                assert_eq!(redacted.get_pixel(x, y).0[3], 255);
            }
        }

        for y in 0..h {
            for x in 0..w {
                let inside = x >= rx && x < rx + rw && y >= ry && y < ry + rh;
                if !inside {
                    assert_eq!(
                        redacted.get_pixel(x, y),
                        original.get_pixel(x, y),
                        "pixel outside redaction rect ({}, {}) was modified",
                        x,
                        y
                    );
                }
            }
        }

        let png = encode_rgba_to_png(&redacted).unwrap();
        let decoded = decode_png_to_rgba(&png).unwrap();
        assert_eq!(decoded.get_pixel(rx + 64, ry + 40), redacted.get_pixel(rx + 64, ry + 40));
    }

    #[test]
    fn blackout_fills_opaque_and_preserves_outside_pixels() {
        let mut original = RgbaImage::from_fn(80, 60, |x, y| Rgba([(x * 3) as u8, (y * 4) as u8, 180, 255]));
        let baseline = original.clone();

        apply_destructive_redactions(
            &mut original,
            &[RedactionRegion {
                x: 15,
                y: 12,
                width: 34,
                height: 24,
                kind: RedactionKind::Blackout,
                strength: 0,
            }],
        );

        for y in 0..60u32 {
            for x in 0..80u32 {
                let inside = (15..49).contains(&x) && (12..36).contains(&y);
                if inside {
                    assert_eq!(original.get_pixel(x, y), &BLACKOUT_RGBA);
                } else {
                    assert_eq!(original.get_pixel(x, y), baseline.get_pixel(x, y));
                }
            }
        }
    }

    #[test]
    fn pixelate_produces_opaque_uniform_blocks_and_preserves_outside() {
        let mut img = RgbaImage::from_fn(64, 64, |x, y| {
            if (x + y) % 2 == 0 {
                Rgba([250, 250, 250, 255])
            } else {
                Rgba([10, 10, 10, 255])
            }
        });
        let baseline = img.clone();

        apply_destructive_redactions(
            &mut img,
            &[RedactionRegion {
                x: 16,
                y: 16,
                width: 32,
                height: 32,
                kind: RedactionKind::Pixelate,
                strength: 16,
            }],
        );

        let expected = *img.get_pixel(16, 16);
        assert_eq!(expected.0[3], 255);
        for y in 16..32u32 {
            for x in 16..32u32 {
                assert_eq!(*img.get_pixel(x, y), expected);
            }
        }
        assert_eq!(img.get_pixel(4, 4), baseline.get_pixel(4, 4));
        assert_eq!(img.get_pixel(60, 60), baseline.get_pixel(60, 60));
    }

    #[test]
    fn serde_roundtrips_all_three_redaction_kinds() {
        for (raw, expected) in [
            ("\"blur\"", RedactionKind::Blur),
            ("\"pixelate\"", RedactionKind::Pixelate),
            ("\"blackout\"", RedactionKind::Blackout),
        ] {
            let parsed: RedactionKind = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }
    }
}
