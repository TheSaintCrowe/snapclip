use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use gif::{DisposalMethod, Encoder, Frame, Repeat};
use image::RgbImage;
use std::borrow::Cow;
use std::io::{Read, Write};

pub const DISCORD_MAX_BYTES: usize = 9_500_000;
pub const LARGEST_GIF_BYTES: usize = 25_000_000;

pub const MAX_GIF_MS: u64 = 60_000;
const MAX_PIXELS: f64 = 1_500_000.0;
const MAX_STORED_BYTES: usize = 700_000_000;

fn clip_size(width: u32, height: u32) -> (u32, u32) {
    let scale = (MAX_PIXELS / (width as f64 * height as f64)).sqrt().min(1.0);
    let size = |v: u32| ((v as f64 * scale).round() as u32).max(1);
    (size(width), size(height))
}

pub fn clip_from_video(
    video: &std::path::Path,
    (from, to): (u64, u64),
    fps: u16,
    mut progress: impl FnMut(u32) -> bool,
) -> Result<Option<Clip>, String> {
    let mut reader = crate::video::VideoReader::open(video)?;
    let to = to.min(reader.duration_ms).min(from + MAX_GIF_MS);
    if from >= to {
        return Err("Choose a part of the video first".to_string());
    }
    if from > 0 {
        reader.jump_to(from)?;
    }
    let (full_w, full_h) = reader.size();
    let (width, height) = clip_size(full_w, full_h);
    let mut clip = Clip::new(width, height);
    let gap = 1000.0 / fps.clamp(5, 24) as f64;
    let mut taken = 0u32;
    let due = |ms: u64, taken: u32| ms + 8 >= from && (ms + 8 - from) as f64 >= taken as f64 * gap;
    while let Some((ms, picture)) = reader.next(|ms| ms < to && due(ms, taken))? {
        if ms >= to {
            break;
        }
        let Some(picture) = picture else { continue };
        let t = ms.saturating_sub(from);
        taken = ((t + 8) as f64 / gap) as u32 + 1;
        let picture = if (width, height) == (full_w, full_h) {
            picture
        } else {
            image::imageops::thumbnail(&picture, width, height)
        };
        clip.push(t as u32, picture.into_raw())?;
        if clip.stored_bytes() > MAX_STORED_BYTES {
            return Err("That part is too long for a GIF. Choose a shorter one".to_string());
        }
        if !progress((t * 100 / (to - from)) as u32) {
            return Ok(None);
        }
    }
    clip.end_ms = (to - from) as u32;
    Ok(Some(clip))
}

const TILE: usize = 16;

struct ClipFrame {
    t_ms: u32,
    changes: Vec<u8>,
}

pub struct Clip {
    pub width: u32,
    pub height: u32,
    pub end_ms: u32,
    frames: Vec<ClipFrame>,
    last: Vec<u8>,
    stored: usize,
}

impl Clip {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, end_ms: 0, frames: Vec::new(), last: Vec::new(), stored: 0 }
    }

    pub fn stored_bytes(&self) -> usize {
        self.stored
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    fn tiles(&self) -> (usize, usize) {
        ((self.width as usize).div_ceil(TILE), (self.height as usize).div_ceil(TILE))
    }

    fn tile_rows(&self, tile: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
        let (w, h) = (self.width as usize, self.height as usize);
        let across = self.tiles().0;
        let (x0, y0) = (tile % across * TILE, tile / across * TILE);
        let x1 = (x0 + TILE).min(w);
        (y0..(y0 + TILE).min(h)).map(move |y| (y * w + x0) * 3..(y * w + x1) * 3)
    }

    pub fn push(&mut self, t_ms: u32, rgb: Vec<u8>) -> Result<(), String> {
        if rgb.len() != self.width as usize * self.height as usize * 3 {
            return Err("Recorded frame has the wrong size".to_string());
        }
        self.end_ms = self.end_ms.max(t_ms);
        let (across, down) = self.tiles();
        let changed: Vec<usize> = (0..across * down)
            .filter(|&t| self.last.is_empty() || self.tile_rows(t).any(|r| self.last[r.clone()] != rgb[r]))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        let pack = |e: std::io::Error| format!("Could not store the recording: {}", e);
        let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
        out.write_all(&(changed.len() as u32).to_le_bytes()).map_err(pack)?;
        for &t in &changed {
            out.write_all(&(t as u32).to_le_bytes()).map_err(pack)?;
        }
        for &t in &changed {
            for r in self.tile_rows(t) {
                out.write_all(&rgb[r]).map_err(pack)?;
            }
        }
        let changes = out.finish().map_err(pack)?;
        self.stored += changes.len();
        self.frames.push(ClipFrame { t_ms, changes });
        self.last = rgb;
        Ok(())
    }

    fn apply(&self, frame: &ClipFrame, picture: &mut [u8]) -> Result<(), String> {
        let broken = |e: std::io::Error| format!("Could not read the recording: {}", e);
        let mut data = Vec::new();
        DeflateDecoder::new(&frame.changes[..]).read_to_end(&mut data).map_err(broken)?;
        let number = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let count = number(0);
        let mut at = 4 + count * 4;
        for i in 0..count {
            for r in self.tile_rows(number(4 + i * 4)) {
                let len = r.len();
                picture[r].copy_from_slice(&data[at..at + len]);
                at += len;
            }
        }
        Ok(())
    }
}

pub struct EncodedGif {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub fits: bool,
}

#[derive(Debug, Clone, Copy)]
struct Quality {
    scale: f64,
    gap_ms: u32,
    tolerance: u8,
}

enum Attempt {
    Done(EncodedGif),
    TooBig(f64),
    Cancelled,
}

pub fn encode_clip(
    clip: &Clip,
    max_bytes: usize,
    mut progress: impl FnMut(u32, u32) -> bool,
) -> Result<Option<EncodedGif>, String> {
    if clip.is_empty() {
        return Err("Nothing was recorded".to_string());
    }
    let smallest = (200.0 / clip.width.max(clip.height) as f64).min(1.0);
    let mut q = Quality { scale: 1.0, gap_ms: 0, tolerance: 0 };
    for number in 1..=9 {
        let over = match encode_once(clip, q, Some(max_bytes), |p| progress(number, p))? {
            Attempt::Done(gif) => return Ok(Some(gif)),
            Attempt::Cancelled => return Ok(None),
            Attempt::TooBig(over) => over,
        };
        if q.scale <= smallest && q.gap_ms >= 200 {
            break;
        }
        let mut need = over * 1.1;
        if q.tolerance == 0 {
            q.tolerance = 5;
        }
        if over > 2.5 && q.gap_ms < 100 {
            q.gap_ms = 100;
            need /= 1.3;
        } else if q.scale <= smallest || (over > 2.5 && q.scale < 0.4) {
            q.gap_ms = 200;
            need /= 1.6;
        }
        q.scale = (q.scale * (1.0 / need).sqrt().clamp(0.3, 0.93)).max(smallest);
    }
    let q = Quality { scale: smallest, gap_ms: 200, tolerance: 8 };
    match encode_once(clip, q, None, |p| progress(10, p))? {
        Attempt::Done(mut gif) => {
            gif.fits = gif.bytes.len() <= max_bytes;
            Ok(Some(gif))
        }
        _ => Ok(None),
    }
}

const FRAMES_PER_PALETTE: usize = 30;
const TRANSPARENT: u8 = 255;

struct Redraw {
    t_ms: u32,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    pixels: Vec<Option<[u8; 3]>>,
}

fn encode_once(
    clip: &Clip,
    q: Quality,
    max_bytes: Option<usize>,
    mut progress: impl FnMut(u32) -> bool,
) -> Result<Attempt, String> {
    let size = |v: u32| ((v as f64 * q.scale).round() as u32).clamp(1, u16::MAX as u32);
    let (w, h) = (size(clip.width), size(clip.height));
    let fail = |e: gif::EncodingError| format!("Could not make the GIF: {}", e);
    let mut encoder = Encoder::new(Vec::new(), w as u16, h as u16, &[]).map_err(fail)?;
    encoder.set_repeat(Repeat::Infinite).map_err(fail)?;

    let mut picture = vec![0u8; clip.width as usize * clip.height as usize * 3];
    let mut shown: Vec<u8> = Vec::new();
    let mut chunk: Vec<Redraw> = Vec::new();
    let mut waiting: Option<(u32, Frame<'static>)> = None;
    let mut lookup = vec![TRANSPARENT; 1 << 24];

    let mut i = 0;
    while i < clip.frames.len() {
        let t_ms = clip.frames[i].t_ms;
        loop {
            clip.apply(&clip.frames[i], &mut picture)?;
            i += 1;
            if i >= clip.frames.len() || clip.frames[i].t_ms >= t_ms + q.gap_ms {
                break;
            }
        }
        let small;
        let current: &[u8] = if (w, h) == (clip.width, clip.height) {
            &picture
        } else {
            let full = RgbImage::from_raw(clip.width, clip.height, std::mem::take(&mut picture))
                .ok_or("Recorded frame has the wrong size")?;
            small = image::imageops::thumbnail(&full, w, h);
            picture = full.into_raw();
            &small
        };
        if let Some(redraw) = find_redraw(&mut shown, current, w as usize, t_ms, q.tolerance) {
            chunk.push(redraw);
        }
        let last = i >= clip.frames.len();
        if chunk.len() < FRAMES_PER_PALETTE && !last {
            continue;
        }

        let palette = make_palette(&chunk);
        lookup.fill(TRANSPARENT);
        for redraw in chunk.drain(..) {
            let t_ms = redraw.t_ms;
            let frame = draw(redraw, &palette, &mut lookup);
            if let Some((since, mut previous)) = waiting.replace((t_ms, frame)) {
                previous.delay = hundredths(since, t_ms);
                encoder.write_frame(&previous).map_err(fail)?;
            }
        }
        let done = t_ms as f64 / clip.end_ms.max(1) as f64;
        let written = encoder.get_ref().len();
        if max_bytes.is_some_and(|max| written > max) {
            let over = written as f64 / done.clamp(0.02, 1.0) / max_bytes.unwrap_or(1) as f64;
            return Ok(Attempt::TooBig(over.max(1.02)));
        }
        if !progress((done * 100.0).min(99.0) as u32) {
            return Ok(Attempt::Cancelled);
        }
    }
    if let Some((since, mut previous)) = waiting {
        previous.delay = hundredths(since, clip.end_ms);
        encoder.write_frame(&previous).map_err(fail)?;
    }
    let bytes = encoder.into_inner().map_err(|e| format!("Could not finish the GIF: {}", e))?;
    if let Some(max) = max_bytes.filter(|max| bytes.len() > *max) {
        return Ok(Attempt::TooBig(bytes.len() as f64 / max as f64));
    }
    Ok(Attempt::Done(EncodedGif { bytes, width: w, height: h, fits: true }))
}

fn hundredths(from_ms: u32, to_ms: u32) -> u16 {
    let at = |ms: u32| (ms + 5) / 10;
    at(to_ms).saturating_sub(at(from_ms)).clamp(2, 60_000) as u16
}

fn find_redraw(shown: &mut Vec<u8>, current: &[u8], w: usize, t_ms: u32, tolerance: u8) -> Option<Redraw> {
    let first = shown.is_empty();
    if first {
        *shown = current.to_vec();
    }
    let differs = |a: &[u8], b: &[u8]| first || (0..3).any(|c| a[c].abs_diff(b[c]) > tolerance);
    let h = current.len() / 3 / w;
    let (mut left, mut right, mut top, mut bottom) = (w, 0, h, 0);
    for y in 0..h {
        let row = y * w * 3..(y + 1) * w * 3;
        if !first && shown[row.clone()] == current[row.clone()] {
            continue;
        }
        let pairs = shown[row.clone()].as_chunks::<3>().0.iter().zip(current[row].as_chunks::<3>().0.iter());
        for (x, (a, b)) in pairs.enumerate() {
            if differs(a, b) {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = y + 1;
            }
        }
    }
    if right == 0 {
        return None;
    }
    let mut pixels = Vec::with_capacity((right - left) * (bottom - top));
    for y in top..bottom {
        for x in left..right {
            let at = (y * w + x) * 3;
            let new = &current[at..at + 3];
            if differs(&shown[at..at + 3], new) {
                shown[at..at + 3].copy_from_slice(new);
                pixels.push(Some([new[0], new[1], new[2]]));
            } else {
                pixels.push(None);
            }
        }
    }
    Some(Redraw { t_ms, left, top, width: right - left, height: bottom - top, pixels })
}

fn make_palette(chunk: &[Redraw]) -> Vec<[u8; 3]> {
    const MAX_SAMPLES: usize = 250_000;
    let total: usize = chunk.iter().map(|r| r.pixels.len()).sum();
    let step = (total / MAX_SAMPLES).max(1) | 1;
    let mut samples: Vec<[u8; 3]> =
        chunk.iter().flat_map(|r| r.pixels.iter().step_by(step).flatten().copied()).collect();
    if samples.is_empty() {
        samples = chunk.iter().flat_map(|r| r.pixels.iter().flatten().copied()).collect();
    }
    samples.sort_unstable();
    let mut common: Vec<(usize, [u8; 3])> = Vec::new();
    for color in &samples {
        match common.last_mut() {
            Some((count, c)) if c == color => *count += 1,
            _ => common.push((1, *color)),
        }
    }
    if common.len() <= TRANSPARENT as usize {
        return common.into_iter().map(|(_, c)| c).collect();
    }
    common.sort_unstable_by(|a, b| b.cmp(a));
    let enough = samples.len() / 400;
    let mut palette: Vec<[u8; 3]> =
        common.iter().take(128).take_while(|(count, _)| *count > enough).map(|(_, c)| *c).collect();
    let rest: Vec<u8> = common[palette.len()..]
        .iter()
        .flat_map(|(count, [r, g, b])| std::iter::repeat_n([*r, *g, *b, 255], (*count).min(64)))
        .flatten()
        .collect();
    let left = TRANSPARENT as usize - palette.len();
    let averaged = color_quant::NeuQuant::new(3, left, &rest).color_map_rgb();
    palette.extend(averaged.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]));
    palette
}

fn draw(redraw: Redraw, palette: &[[u8; 3]], lookup: &mut [u8]) -> Frame<'static> {
    let nearest = |c: [u8; 3]| {
        let distance = |p: &[u8; 3]| -> i32 {
            let d = |i: usize| p[i] as i32 - c[i] as i32;
            3 * d(0) * d(0) + 6 * d(1) * d(1) + d(2) * d(2)
        };
        (0..palette.len()).min_by_key(|&i| distance(&palette[i])).unwrap_or(0) as u8
    };
    let buffer: Vec<u8> = redraw
        .pixels
        .iter()
        .map(|pixel| {
            let Some(c) = *pixel else {
                return TRANSPARENT;
            };
            let slot = &mut lookup[(c[0] as usize) << 16 | (c[1] as usize) << 8 | c[2] as usize];
            if *slot == TRANSPARENT {
                *slot = nearest(c);
            }
            *slot
        })
        .collect();
    let mut colors = palette.concat();
    colors.resize(256 * 3, 0);
    Frame {
        dispose: DisposalMethod::Keep,
        transparent: Some(TRANSPARENT),
        left: redraw.left as u16,
        top: redraw.top as u16,
        width: redraw.width as u16,
        height: redraw.height as u16,
        palette: Some(colors),
        buffer: Cow::Owned(buffer),
        ..Frame::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::gif::GifDecoder, AnimationDecoder, RgbaImage};

    fn play(gif: &[u8]) -> Vec<(u32, RgbaImage)> {
        GifDecoder::new(std::io::Cursor::new(gif))
            .unwrap()
            .into_frames()
            .map(|f| {
                let f = f.unwrap();
                let (ms, per) = f.delay().numer_denom_ms();
                (ms / per, f.into_buffer())
            })
            .collect()
    }

    fn desktop(w: u32, h: u32, box_x: u32) -> Vec<u8> {
        RgbImage::from_fn(w, h, |x, y| {
            image::Rgb(if x >= box_x && x < box_x + 30 && (40..70).contains(&y) {
                [220, 30, 40]
            } else if y % 20 < 3 && x > 10 {
                [90, 95, 100]
            } else {
                [250, 251, 252]
            })
        })
        .into_raw()
    }

    fn video(w: u32, h: u32, t: u32) -> Vec<u8> {
        let mut seed = t.wrapping_mul(7919) + 1;
        RgbImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let noise = (seed >> 16) % 24;
            image::Rgb([
                ((x + t * 9) % 232 + noise) as u8,
                ((y * 2 + t * 5) % 232 + noise) as u8,
                ((x + y + t * 3) % 232 + noise) as u8,
            ])
        })
        .into_raw()
    }

    #[test]
    fn plays_back_the_exact_pictures_at_the_right_speed() {
        let mut clip = Clip::new(200, 120);
        let times = [0, 67, 133, 200, 900];
        for (i, t) in times.iter().enumerate() {
            clip.push(*t, desktop(200, 120, 10 + i as u32 * 25)).unwrap();
        }
        clip.push(1000, desktop(200, 120, 110)).unwrap();
        clip.end_ms = 1500;
        let gif = encode_clip(&clip, DISCORD_MAX_BYTES, |_, _| true).unwrap().unwrap();
        assert!(gif.fits && (gif.width, gif.height) == (200, 120));
        let frames = play(&gif.bytes);
        assert_eq!(frames.len(), 5);
        for (i, (_, picture)) in frames.iter().enumerate() {
            let want = desktop(200, 120, 10 + i as u32 * 25);
            let got: Vec<u8> = picture.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
            assert!(got == want, "picture {}", i);
        }
        let shown: Vec<u32> = frames.iter().map(|f| f.0).collect();
        assert_eq!(shown, [70, 60, 70, 700, 600]);
    }

    #[test]
    fn still_screen_costs_almost_nothing() {
        let mut clip = Clip::new(640, 360);
        for i in 0..200 {
            clip.push(i * 66, desktop(640, 360, 50)).unwrap();
        }
        clip.end_ms = 60_000;
        assert_eq!(clip.frames.len(), 1);
        assert!(clip.stored_bytes() < 60_000, "{}", clip.stored_bytes());
        let frames = play(&encode_clip(&clip, DISCORD_MAX_BYTES, |_, _| true).unwrap().unwrap().bytes);
        assert_eq!(frames.iter().map(|f| f.0).sum::<u32>(), 60_000);
    }

    #[test]
    fn busy_video_is_shrunk_until_it_fits_and_keeps_its_length() {
        let mut clip = Clip::new(480, 270);
        for i in 0..60 {
            clip.push(i * 66, video(480, 270, i)).unwrap();
        }
        clip.end_ms = 4000;
        let gif = encode_clip(&clip, 900_000, |_, _| true).unwrap().unwrap();
        assert!(gif.fits && gif.bytes.len() <= 900_000 && gif.width < 480);
        assert!(gif.bytes.len() > 250_000, "far smaller than needed: {}", gif.bytes.len());
        let frames = play(&gif.bytes);
        let length: u32 = frames.iter().map(|f| f.0).sum();
        assert!(length.abs_diff(4000) <= 20, "{}", length);
    }

    #[test]
    fn colors_of_a_video_stay_close() {
        let mut clip = Clip::new(240, 160);
        for i in 0..5 {
            clip.push(i * 66, video(240, 160, i)).unwrap();
        }
        clip.end_ms = 400;
        let gif = encode_clip(&clip, DISCORD_MAX_BYTES, |_, _| true).unwrap().unwrap();
        let picture = &play(&gif.bytes)[4].1;
        let want = video(240, 160, 4);
        let off: u64 = picture
            .pixels()
            .zip(want.as_chunks::<3>().0.iter())
            .map(|(p, w)| (0..3).map(|c| p[c].abs_diff(w[c]) as u64).sum::<u64>())
            .sum();
        let average = off as f64 / want.len() as f64;
        assert!(average < 14.0, "{}", average);
    }

    #[test]
    fn can_be_cancelled_and_never_makes_an_empty_gif() {
        let mut clip = Clip::new(64, 64);
        assert!(encode_clip(&clip, 1000, |_, _| true).is_err());
        clip.push(0, desktop(64, 64, 5)).unwrap();
        assert!(encode_clip(&clip, 1_000_000, |_, _| false).unwrap().is_none());
        assert!(clip.push(1, vec![0; 5]).is_err());
    }

    #[test]
    #[ignore]
    fn a_minute_of_video_in_reasonable_time() {
        let mut clip = Clip::new(1280, 720);
        let started = std::time::Instant::now();
        for i in 0..900 {
            clip.push(i * 66, video(1280, 720, i)).unwrap();
        }
        clip.end_ms = 60_000;
        println!("stored {} MB in {:?}", clip.stored_bytes() / 1_000_000, started.elapsed());
        let started = std::time::Instant::now();
        let gif = encode_clip(&clip, DISCORD_MAX_BYTES, |_, _| true).unwrap().unwrap();
        println!(
            "{}x{} {} bytes, fits {}, {:?}",
            gif.width,
            gif.height,
            gif.bytes.len(),
            gif.fits,
            started.elapsed()
        );
    }
}
