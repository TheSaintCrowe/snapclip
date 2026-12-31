pub fn bgra_to_nv12(bgra: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
    out.resize(width * height * 3 / 2, 0);
    let (luma, chroma) = out.split_at_mut(width * height);
    let parts = if width * height > 700_000 { 4 } else { 1 };
    let pairs = (height / 2).div_ceil(parts).max(1);
    std::thread::scope(|s| {
        let work = bgra
            .chunks(pairs * 2 * width * 4)
            .zip(luma.chunks_mut(pairs * 2 * width))
            .zip(chroma.chunks_mut(pairs * width));
        for (n, ((from, y), uv)) in work.enumerate() {
            if n + 1 == parts {
                convert(from, width, y, uv);
            } else {
                s.spawn(move || convert(from, width, y, uv));
            }
        }
    });
}

fn convert(bgra: &[u8], width: usize, luma: &mut [u8], chroma: &mut [u8]) {
    for (px, y) in bgra.as_chunks::<4>().0.iter().zip(luma.iter_mut()) {
        let (b, g, r) = (px[0] as u32, px[1] as u32, px[2] as u32);
        *y = ((47 * r + 157 * g + 16 * b + 128) / 256 + 16) as u8;
    }
    let rows = bgra.chunks_exact(width * 8).zip(chroma.chunks_exact_mut(width));
    for (two, uv) in rows {
        let (top, bottom) = two.split_at(width * 4);
        let blocks = top.as_chunks::<8>().0.iter().zip(bottom.as_chunks::<8>().0.iter());
        for ((t, l), to) in blocks.zip(uv.as_chunks_mut::<2>().0.iter_mut()) {
            let sum = |i: usize| t[i] as i32 + t[i + 4] as i32 + l[i] as i32 + l[i + 4] as i32;
            let (b, g, r) = (sum(0), sum(1), sum(2));
            to[0] = (((-26 * r - 86 * g + 112 * b + 512) >> 10) + 128) as u8;
            to[1] = (((112 * r - 102 * g - 10 * b + 512) >> 10) + 128) as u8;
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub stride: usize,
    pub rows: usize,
    pub width: usize,
    pub height: usize,
}

pub fn nv12_to_rgb(data: &[u8], l: Layout) -> Result<Vec<u8>, String> {
    if l.width > l.stride || l.height > l.rows || data.len() < l.stride * l.rows * 3 / 2 {
        return Err("The video has an unexpected format".to_string());
    }
    let color = &data[l.stride * l.rows..];
    let mut rgb = vec![0u8; l.width * l.height * 3];
    for (row, line) in rgb.chunks_exact_mut(l.width * 3).enumerate() {
        let luma = &data[row * l.stride..];
        let uv = &color[row / 2 * l.stride..];
        for (x, to) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let y = 298 * (luma[x] as i32 - 16);
            let (u, v) = (uv[x & !1] as i32 - 128, uv[x | 1] as i32 - 128);
            to[0] = ((y + 459 * v + 128) >> 8).clamp(0, 255) as u8;
            to[1] = ((y - 55 * u - 136 * v + 128) >> 8).clamp(0, 255) as u8;
            to[2] = ((y + 541 * u + 128) >> 8).clamp(0, 255) as u8;
        }
    }
    Ok(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_way_there_and_back() {
        for (w, h) in [(64, 48), (1200, 800)] {
            for c in [[0, 0, 0], [255, 255, 255], [239, 68, 68], [16, 185, 129], [59, 130, 246], [11, 11, 13]]
            {
                let bgra = [c[2], c[1], c[0], 255].repeat(w * h);
                let mut nv12 = Vec::new();
                bgra_to_nv12(&bgra, w, h, &mut nv12);
                let layout = Layout { stride: w, rows: h, width: w, height: h };
                let rgb = nv12_to_rgb(&nv12, layout).unwrap();
                for px in rgb.as_chunks::<3>().0 {
                    for i in 0..3 {
                        assert!((px[i] as i32 - c[i] as i32).abs() <= 4, "{c:?} became {px:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_pixel_lands_in_its_place() {
        let (w, h) = (1200usize, 802usize);
        let bgra: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let v = ((i % w) / 8 + (i / w) / 4) as u8;
                [v, v, v, 255]
            })
            .collect();
        let mut nv12 = Vec::new();
        bgra_to_nv12(&bgra, w, h, &mut nv12);
        let rgb = nv12_to_rgb(&nv12, Layout { stride: w, rows: h, width: w, height: h }).unwrap();
        for (a, b) in rgb.as_chunks::<3>().0.iter().zip(bgra.as_chunks::<4>().0.iter()) {
            assert!((a[1] as i32 - b[1] as i32).abs() <= 3);
        }
    }

    #[test]
    fn odd_layouts_are_refused_not_read_past_the_end() {
        let l = Layout { stride: 64, rows: 48, width: 64, height: 48 };
        assert!(nv12_to_rgb(&[0; 100], l).is_err());
        assert!(nv12_to_rgb(&[0; 9000], Layout { width: 65, ..l }).is_err());
    }
}
