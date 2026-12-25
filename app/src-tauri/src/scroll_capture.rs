use crate::capture::{capture_rect_rgba, cursor_position, CaptureRect};
use image::RgbaImage;

pub const MAX_SCROLL_FRAMES: usize = 40;
pub const MAX_SCROLL_HEIGHT: u32 = 24_000;

pub const MIN_SCROLL_AREA_HEIGHT: u32 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollEnd {
    Bottom,
    Stopped,
    LimitReached,
    DidNotMove,
    LostTrack,
}

pub fn frames_identical(a: &RgbaImage, b: &RgbaImage) -> bool {
    if a.width() != b.width() || a.height() != b.height() {
        return false;
    }
    let a_raw = a.as_raw();
    let b_raw = b.as_raw();
    if a_raw == b_raw {
        return true;
    }
    let w = a.width();
    let h = a.height();
    if w == 0 || h == 0 {
        return true;
    }
    let x_margin = (w / 25).min(w / 4);
    let x_start = x_margin;
    let x_end = (w - x_margin).max(x_start + 1);
    let step_x = ((x_end - x_start) / 64).max(1);
    let step_y = (h / 64).max(1);

    let mut diff_sum: u64 = 0;
    let mut samples: u64 = 0;
    let mut y = 0;
    while y < h {
        let mut x = x_start;
        while x < x_end {
            let pa = a.get_pixel(x, y).0;
            let pb = b.get_pixel(x, y).0;
            diff_sum += (pa[0] as i32 - pb[0] as i32).unsigned_abs() as u64
                + (pa[1] as i32 - pb[1] as i32).unsigned_abs() as u64
                + (pa[2] as i32 - pb[2] as i32).unsigned_abs() as u64;
            samples += 3;
            x += step_x;
        }
        y += step_y;
    }
    if samples == 0 {
        return true;
    }
    (diff_sum as f64 / samples as f64) <= 0.5
}

pub fn find_vertical_overlap(
    top: &RgbaImage,
    bottom: &RgbaImage,
    min_overlap: u32,
    max_overlap: u32,
) -> Option<u32> {
    const MAX_MISMATCH: f64 = 0.35;

    let w = top.width();
    if w != bottom.width() || w == 0 {
        return None;
    }
    let th = top.height();
    let lo = min_overlap.max(1);
    let hi = max_overlap.min(th).min(bottom.height());

    let x_margin = if w >= 80 { (w / 25).min(24) } else { 0 };
    let columns = (x_margin, w - x_margin);

    let mut likely: Vec<(f64, u32)> = (lo..=hi)
        .filter_map(|ov| Some((strip_mismatch(top, bottom, ov, columns, 24, 96)?, ov)))
        .filter(|(score, _)| *score <= MAX_MISMATCH)
        .collect();
    likely.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    likely.truncate(24);
    likely
        .into_iter()
        .filter_map(|(_, ov)| Some((strip_mismatch(top, bottom, ov, columns, ov, 400)?, ov)))
        .filter(|(score, _)| *score <= MAX_MISMATCH)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, ov)| ov)
}

fn strip_mismatch(
    top: &RgbaImage,
    bottom: &RgbaImage,
    ov: u32,
    (x_start, x_end): (u32, u32),
    rows: u32,
    cols: u32,
) -> Option<f64> {
    const MIN_DETAIL: f64 = 0.75;
    let first_row = top.height() - ov;
    let step_y = (ov / rows).max(1) as usize;
    let step_x = ((x_end - x_start) / cols).max(1) as usize;
    let samples = || {
        (0..ov).step_by(step_y).flat_map(move |row| {
            (x_start..x_end)
                .step_by(step_x)
                .map(move |x| (top.get_pixel(x, first_row + row).0, bottom.get_pixel(x, row).0))
        })
    };
    let mut n = 0f64;
    let mut mean = [0f64; 3];
    for (a, b) in samples() {
        n += 1.0;
        for c in 0..3 {
            mean[c] += (a[c] as f64 + b[c] as f64) / 2.0;
        }
    }
    mean.iter_mut().for_each(|m| *m /= n);
    let (mut diff, mut detail) = (0f64, 0f64);
    for (a, b) in samples() {
        for c in 0..3 {
            diff += (a[c] as f64 - b[c] as f64).abs();
            detail += ((a[c] as f64 - mean[c]).abs() + (b[c] as f64 - mean[c]).abs()) / 2.0;
        }
    }
    (detail / (n * 3.0) >= MIN_DETAIL).then(|| diff / detail)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    Rows(u32),
    SameAsLast,
    NoMatch,
    Full,
}

pub struct Stitcher {
    rows: Vec<u8>,
    max_height: u32,
    last: RgbaImage,
}

impl Stitcher {
    pub fn new(first: RgbaImage, max_height: u32) -> Self {
        let max_height = max_height.clamp(1, MAX_SCROLL_HEIGHT);
        let keep = first.height().min(max_height) as usize * first.width() as usize * 4;
        Self { rows: first.as_raw()[..keep].to_vec(), max_height, last: first }
    }

    fn row_bytes(&self) -> usize {
        self.last.width() as usize * 4
    }

    fn height(&self) -> u32 {
        (self.rows.len() / self.row_bytes().max(1)) as u32
    }

    pub fn push(&mut self, frame: RgbaImage) -> Added {
        if frames_identical(&self.last, &frame) {
            return Added::SameAsLast;
        }
        let h = frame.height();
        let Some(overlap) = find_vertical_overlap(&self.last, &frame, h / 5, h.saturating_sub(1)) else {
            return Added::NoMatch;
        };
        let room = self.max_height - self.height();
        if room == 0 {
            return Added::Full;
        }
        let fresh = h - overlap;
        let start = overlap as usize * self.row_bytes();
        let end = start + fresh.min(room) as usize * self.row_bytes();
        self.rows.extend_from_slice(&frame.as_raw()[start..end]);
        self.last = frame;
        Added::Rows(fresh)
    }

    pub fn finish(self) -> Result<RgbaImage, String> {
        let h = self.height();
        RgbaImage::from_raw(self.last.width(), h, self.rows)
            .ok_or_else(|| "Could not put the scrolling capture together".to_string())
    }
}

fn grab_when_still(
    grab: &mut impl FnMut() -> Result<RgbaImage, String>,
    wait: &mut impl FnMut(u64),
) -> Result<RgbaImage, String> {
    wait(160);
    let mut frame = grab()?;
    for _ in 0..10 {
        wait(80);
        let again = grab()?;
        let still = frames_identical(&frame, &again);
        frame = again;
        if still {
            break;
        }
    }
    Ok(frame)
}

pub fn collect_scroll(
    mut grab: impl FnMut() -> Result<RgbaImage, String>,
    mut scroll_down: impl FnMut(i32) -> Result<(), String>,
    mut stopped: impl FnMut() -> bool,
    mut wait: impl FnMut(u64),
) -> Result<(RgbaImage, ScrollEnd), String> {
    let first = grab()?;
    let step_goal = first.height() as i32 * 6 / 10;
    let mut stitcher = Stitcher::new(first, MAX_SCROLL_HEIGHT);
    let mut notches = 1;
    let mut px_per_notch = 1;
    let mut end = ScrollEnd::LimitReached;

    for step in 1..MAX_SCROLL_FRAMES {
        if stopped() {
            end = ScrollEnd::Stopped;
            break;
        }
        scroll_down(notches)?;
        let Ok(mut frame) = grab_when_still(&mut grab, &mut wait) else {
            end = ScrollEnd::LostTrack;
            break;
        };
        if frames_identical(&stitcher.last, &frame) {
            wait(300);
            if let Ok(again) = grab_when_still(&mut grab, &mut wait) {
                frame = again;
            }
        }
        match stitcher.push(frame) {
            Added::Rows(px) => {
                px_per_notch = px_per_notch.max(px as i32 / notches);
                notches = (step_goal / px_per_notch).clamp(1, 10);
            }
            Added::SameAsLast => {
                end = if step == 1 { ScrollEnd::DidNotMove } else { ScrollEnd::Bottom };
                break;
            }
            Added::NoMatch => {
                end = ScrollEnd::LostTrack;
                break;
            }
            Added::Full => break,
        }
    }
    Ok((stitcher.finish()?, end))
}

pub fn capture_scrolling_area(rect: CaptureRect) -> Result<(RgbaImage, ScrollEnd), String> {
    let center_x = rect.x + rect.width as i32 / 2;
    let center_y = rect.y + rect.height as i32 / 2;
    let mouse_was = cursor_position();
    let _ = escape_pressed();
    let result = collect_scroll(
        || capture_rect_rgba(rect.clone()),
        |notches| send_scroll_wheel_at(center_x, center_y, -notches),
        escape_pressed,
        |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
    );
    move_cursor(mouse_was.0, mouse_was.1);
    result
}

#[cfg(windows)]
fn move_cursor(x: i32, y: i32) {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos(x, y) };
}

#[cfg(windows)]
fn escape_pressed() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
    unsafe { GetAsyncKeyState(VK_ESCAPE as i32) != 0 }
}

#[cfg(not(windows))]
fn move_cursor(_x: i32, _y: i32) {}

#[cfg(not(windows))]
fn escape_pressed() -> bool {
    false
}

#[cfg(windows)]
pub fn send_scroll_wheel_at(center_x: i32, center_y: i32, wheel_notches: i32) -> Result<(), String> {
    use std::mem::size_of;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos;

    unsafe {
        SetCursorPos(center_x, center_y);
        let delta = wheel_notches * 120;
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let sent = SendInput(1, &input, size_of::<INPUT>() as i32);
        if sent == 0 {
            return Err("Win32 SendInput(MOUSEEVENTF_WHEEL) returned 0".to_string());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn send_scroll_wheel_at(_center_x: i32, _center_y: i32, _wheel_notches: i32) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn make_synthetic_doc(width: u32, height: u32) -> RgbaImage {
        let mut doc = RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let r = ((y * 7 + x * 3) % 251) as u8;
                let g = ((y * 13 + x * 5 + 40) % 251) as u8;
                let b = ((y * 19 + x * 11 + 90) % 251) as u8;
                doc.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        doc
    }

    fn slice_frame(doc: &RgbaImage, y0: u32, h: u32) -> RgbaImage {
        let w = doc.width();
        let mut frame = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                frame.put_pixel(x, y, *doc.get_pixel(x, y0 + y));
            }
        }
        frame
    }

    fn stitch(frames: Vec<RgbaImage>, max_height: u32) -> RgbaImage {
        let mut frames = frames.into_iter();
        let mut st = Stitcher::new(frames.next().unwrap(), max_height);
        for f in frames {
            if !matches!(st.push(f), Added::Rows(_)) {
                break;
            }
        }
        st.finish().unwrap()
    }

    fn make_text_page(width: u32, height: u32) -> RgbaImage {
        let mut page = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) & 0x7fff
        };
        let mut y = 10;
        while y + 12 < height {
            let mut x = 20 + rnd() % 30;
            let line_end = width * (50 + rnd() % 45) / 100;
            while x < line_end {
                let len = 4 + rnd() % 30;
                for dy in 0..10 {
                    for dx in 0..len.min(width - x) {
                        if (dx * 7 + dy * 5 + len) % 3 != 0 {
                            page.put_pixel(x + dx, y + dy, Rgba([30, 30, 30, 255]));
                        }
                    }
                }
                x += len + 6;
            }
            y += if rnd() % 9 == 0 { 90 } else { 20 };
        }
        page
    }

    fn run_on_page(
        page: &RgbaImage,
        view_h: u32,
        notch_px: u32,
        stop_after: usize,
    ) -> (RgbaImage, ScrollEnd) {
        let pos = std::cell::Cell::new(0u32);
        let turns = std::cell::Cell::new(0usize);
        collect_scroll(
            || Ok(slice_frame(page, pos.get(), view_h)),
            |n| {
                turns.set(turns.get() + 1);
                pos.set((pos.get() + n as u32 * notch_px).min(page.height() - view_h));
                Ok(())
            },
            || turns.get() >= stop_after,
            |_| {},
        )
        .unwrap()
    }

    #[test]
    fn whole_page_comes_out_exactly_for_any_area_and_wheel_speed() {
        let page = make_text_page(500, 4000);
        for (view_h, notch_px) in [(700, 100), (300, 100), (900, 53), (240, 100), (640, 120)] {
            let (img, end) = run_on_page(&page, view_h, notch_px, usize::MAX);
            assert_eq!(img.as_raw().len(), page.as_raw().len(), "{} {}", view_h, notch_px);
            assert!(img == page, "{} {}", view_h, notch_px);
            assert_eq!(end, ScrollEnd::Bottom);
        }
    }

    #[test]
    fn pieces_that_do_not_line_up_are_never_glued_on() {
        let page = make_text_page(500, 4000);
        let (img, end) = run_on_page(&page, 300, 420, usize::MAX);
        assert_eq!(end, ScrollEnd::LostTrack);
        assert!(img == slice_frame(&page, 0, 300));
    }

    #[test]
    fn low_area_never_gives_a_wrong_picture() {
        let page = make_text_page(500, 4000);
        let (img, _) = run_on_page(&page, 160, 100, usize::MAX);
        assert!(img == slice_frame(&page, 0, img.height()));
    }

    #[test]
    fn stopping_and_not_moving_are_reported() {
        let page = make_text_page(500, 4000);
        let (img, end) = run_on_page(&page, 700, 100, 2);
        assert_eq!(end, ScrollEnd::Stopped);
        assert!(img.height() > 700 && img == slice_frame(&page, 0, img.height()));
        assert_eq!(run_on_page(&page, 700, 0, usize::MAX).1, ScrollEnd::DidNotMove);
    }

    #[test]
    fn synthetic_overlapping_frames_stitch_to_exact_height_and_pixels() {
        let doc = make_synthetic_doc(120, 260);
        let frames = vec![slice_frame(&doc, 0, 100), slice_frame(&doc, 80, 100), slice_frame(&doc, 160, 100)];
        assert!(stitch(frames, MAX_SCROLL_HEIGHT) == doc);
    }

    #[test]
    fn identical_consecutive_frames_trigger_early_bottom_stop() {
        let doc = make_synthetic_doc(100, 160);
        let f1 = slice_frame(&doc, 60, 100);
        assert!(frames_identical(&f1, &f1.clone()));
        assert!(!frames_identical(&slice_frame(&doc, 0, 100), &f1));
        let frames = vec![slice_frame(&doc, 0, 100), f1.clone(), f1, slice_frame(&doc, 0, 100)];
        assert!(stitch(frames, MAX_SCROLL_HEIGHT) == doc);
    }

    #[test]
    fn height_limit_is_respected() {
        let doc = make_synthetic_doc(40, 3200);
        let frames = (0..50u32).map(|i| slice_frame(&doc, i * 60, 100)).collect();
        assert_eq!(stitch(frames, 500).height(), 500);
    }
}
