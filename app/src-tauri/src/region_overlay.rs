use crate::capture::{capture_rect_rgba, CaptureRect};
use crate::eyedropper::ColorFormat;
use image::RgbaImage;
use std::sync::Arc;

mod window;

use window::run_overlay;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Region,
    Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPick {
    Region(SelectedRegion),
    Click { x: u32, y: u32 },
    Color { x: u32, y: u32, format: ColorFormat },
}

pub const MIN_REGION_PX: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[inline]
pub fn dim_rgb_55(channel: u8) -> u8 {
    ((channel as u16 * 55) / 100) as u8
}

#[allow(clippy::too_many_arguments)]
pub fn normalize_region_rect(
    start_x: i32,
    start_y: i32,
    end_x: i32,
    end_y: i32,
    origin_x: i32,
    origin_y: i32,
    max_w: u32,
    max_h: u32,
) -> Option<SelectedRegion> {
    if max_w < MIN_REGION_PX || max_h < MIN_REGION_PX {
        return None;
    }
    let left = start_x.min(end_x) - origin_x;
    let top = start_y.min(end_y) - origin_y;
    let right = start_x.max(end_x) - origin_x;
    let bottom = start_y.max(end_y) - origin_y;

    let max_wi = max_w as i32;
    let max_hi = max_h as i32;

    let cx0 = left.clamp(0, max_wi);
    let cy0 = top.clamp(0, max_hi);
    let cx1 = right.clamp(0, max_wi);
    let cy1 = bottom.clamp(0, max_hi);

    let w = (cx1 - cx0).max(0) as u32;
    let h = (cy1 - cy0).max(0) as u32;

    if w < MIN_REGION_PX || h < MIN_REGION_PX {
        return None;
    }

    Some(SelectedRegion { x: cx0 as u32, y: cy0 as u32, width: w, height: h })
}

pub fn crop_rgba_region(frozen: &RgbaImage, sel: &SelectedRegion) -> Result<RgbaImage, String> {
    if sel.width == 0 || sel.height == 0 {
        return Err("Selected region has zero area".to_string());
    }
    let x1 = sel.x.checked_add(sel.width).ok_or_else(|| "Selected region x overflow".to_string())?;
    let y1 = sel.y.checked_add(sel.height).ok_or_else(|| "Selected region y overflow".to_string())?;
    if x1 > frozen.width() || y1 > frozen.height() {
        return Err("Selected region exceeds frozen desktop bounds".to_string());
    }

    let mut out = RgbaImage::new(sel.width, sel.height);
    for dy in 0..sel.height {
        for dx in 0..sel.width {
            out.put_pixel(dx, dy, *frozen.get_pixel(sel.x + dx, sel.y + dy));
        }
    }
    Ok(out)
}

pub fn compute_pill_position(
    sel_x: i32,
    sel_y: i32,
    pill_w: i32,
    pill_h: i32,
    screen_w: i32,
    screen_h: i32,
) -> (i32, i32) {
    let margin = 8;
    let preferred_y = sel_y - pill_h - margin;
    let raw_y = if preferred_y < margin { sel_y + margin } else { preferred_y };
    let max_x = (screen_w - pill_w - margin).max(margin);
    let max_y = (screen_h - pill_h - margin).max(margin);
    (sel_x.clamp(margin, max_x), raw_y.clamp(margin, max_y))
}

pub fn compute_loupe_position(
    mouse: (i32, i32),
    size: (i32, i32),
    bounds: (i32, i32, i32, i32),
) -> (i32, i32) {
    const GAP: i32 = 24;
    let place = |at: i32, len: i32, lo: i32, hi: i32| {
        let after = at + GAP;
        let pos = if after + len <= hi { after } else { at - GAP - len };
        pos.clamp(lo, (hi - len).max(lo))
    };
    (place(mouse.0, size.0, bounds.0, bounds.2), place(mouse.1, size.1, bounds.1, bounds.3))
}

fn freeze_desktop() -> Result<(Arc<RgbaImage>, (i32, i32)), String> {
    let area = crate::capture::virtual_desktop_rect();
    let origin = (area.x, area.y);
    Ok((Arc::new(capture_rect_rgba(area)?), origin))
}

pub fn select_region_interactive() -> Result<Option<RgbaImage>, String> {
    let (frozen, origin) = freeze_desktop()?;
    match run_overlay(frozen.clone(), origin, OverlayKind::Region, "")? {
        Some(OverlayPick::Region(sel)) => crop_rgba_region(&frozen, &sel).map(Some),
        _ => Ok(None),
    }
}

fn on_screen(origin: (i32, i32), sel: SelectedRegion) -> CaptureRect {
    CaptureRect {
        x: origin.0 + sel.x as i32,
        y: origin.1 + sel.y as i32,
        width: sel.width,
        height: sel.height,
    }
}

pub fn select_region_rect(hint: &str) -> Result<Option<CaptureRect>, String> {
    let (frozen, origin) = freeze_desktop()?;
    match run_overlay(frozen, origin, OverlayKind::Region, hint)? {
        Some(OverlayPick::Region(sel)) => Ok(Some(on_screen(origin, sel))),
        _ => Ok(None),
    }
}

pub fn select_region_or_screen(hint: &str) -> Result<Option<CaptureRect>, String> {
    let (frozen, origin) = freeze_desktop()?;
    Ok(match run_overlay(frozen, origin, OverlayKind::Region, hint)? {
        Some(OverlayPick::Region(sel)) => Some(on_screen(origin, sel)),
        Some(OverlayPick::Click { x, y }) => {
            crate::capture::monitor_rect_at(origin.0 + x as i32, origin.1 + y as i32)
        }
        _ => None,
    })
}

pub fn pick_color_interactive() -> Result<Option<([u8; 3], ColorFormat)>, String> {
    let (frozen, origin) = freeze_desktop()?;
    let hint = "Click to copy the color \u{00B7} Tab changes the format \u{00B7} Esc cancels";
    match run_overlay(frozen.clone(), origin, OverlayKind::Color, hint)? {
        Some(OverlayPick::Color { x, y, format }) => {
            let [r, g, b, _] = frozen.get_pixel(x, y).0;
            Ok(Some(([r, g, b], format)))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn normalize_handles_all_four_drag_directions() {
        assert_eq!(
            normalize_region_rect(100, 200, 420, 380, 0, 0, 1920, 1080),
            Some(SelectedRegion { x: 100, y: 200, width: 320, height: 180 })
        );
        assert_eq!(
            normalize_region_rect(420, 380, 100, 200, 0, 0, 1920, 1080),
            Some(SelectedRegion { x: 100, y: 200, width: 320, height: 180 })
        );
        assert_eq!(
            normalize_region_rect(420, 200, 100, 380, 0, 0, 1920, 1080),
            Some(SelectedRegion { x: 100, y: 200, width: 320, height: 180 })
        );
        assert_eq!(
            normalize_region_rect(100, 380, 420, 200, 0, 0, 1920, 1080),
            Some(SelectedRegion { x: 100, y: 200, width: 320, height: 180 })
        );
    }

    #[test]
    fn normalize_handles_negative_multi_monitor_origins_and_clamping() {
        let sel = normalize_region_rect(-1500, -100, -900, 300, -1920, -200, 3840, 1280).unwrap();
        assert_eq!(sel, SelectedRegion { x: 420, y: 100, width: 600, height: 400 });

        let clamped = normalize_region_rect(-2100, -500, -1800, 50, -1920, -200, 3840, 1280).unwrap();
        assert_eq!(clamped, SelectedRegion { x: 0, y: 0, width: 120, height: 250 });
    }

    #[test]
    fn normalize_cancels_selections_smaller_than_4px() {
        assert_eq!(normalize_region_rect(50, 50, 50, 50, 0, 0, 1920, 1080), None);
        assert_eq!(normalize_region_rect(50, 50, 53, 80, 0, 0, 1920, 1080), None);
        assert_eq!(normalize_region_rect(50, 50, 80, 53, 0, 0, 1920, 1080), None);
        assert!(normalize_region_rect(50, 50, 54, 54, 0, 0, 1920, 1080).is_some());
    }

    #[test]
    fn dim_rgb_55_dims_by_45_percent() {
        assert_eq!(dim_rgb_55(0), 0);
        assert_eq!(dim_rgb_55(100), 55);
        assert_eq!(dim_rgb_55(200), 110);
        assert_eq!(dim_rgb_55(255), 140);
    }

    #[test]
    fn pill_position_flips_below_near_top_edge_and_clamps() {
        assert_eq!(compute_pill_position(200, 120, 90, 24, 1920, 1080), (200, 88));
        assert_eq!(compute_pill_position(200, 10, 90, 24, 1920, 1080), (200, 18));
        assert_eq!(compute_pill_position(1900, 200, 90, 24, 1920, 1080), (1822, 168));
    }

    #[test]
    fn loupe_stays_on_the_screen_the_mouse_is_on() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(compute_loupe_position((100, 100), (154, 182), screen), (124, 124));
        assert_eq!(compute_loupe_position((1900, 1070), (154, 182), screen), (1722, 864));
        let second = (1920, 0, 3840, 1080);
        assert_eq!(compute_loupe_position((3830, 5), (154, 182), second), (3652, 29));
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_overlay_returns_the_clicked_pixel_the_dragged_box_or_cancel() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_TAB};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW, WM_KEYDOWN, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
        };
        unsafe extern "system" fn find(hwnd: windows_sys::Win32::Foundation::HWND, out: isize) -> i32 {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let mut buf = [0u16; 64];
            let n = GetClassNameW(hwnd, buf.as_mut_ptr(), 64) as usize;
            if pid == std::process::id()
                && String::from_utf16_lossy(&buf[..n]).starts_with("SnapClipRegionOverlay")
            {
                *(out as *mut isize) = hwnd as isize;
                return 0;
            }
            1
        }
        let run = |kind, script: Vec<(u32, usize, (i32, i32))>| {
            let img = Arc::new(RgbaImage::from_fn(360, 260, |x, y| Rgba([(x / 2) as u8, y as u8, 77, 255])));
            let sender = std::thread::spawn(move || {
                let mut hwnd = 0isize;
                for _ in 0..100 {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    unsafe { EnumWindows(Some(find), &mut hwnd as *mut isize as isize) };
                    if hwnd != 0 {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
                for (msg, w, (x, y)) in script {
                    unsafe { PostMessageW(hwnd as _, msg, w, (y << 16 | x) as isize) };
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
            });
            let got = run_overlay(img, (40, 40), kind, "test").unwrap();
            sender.join().unwrap();
            got
        };
        let at = (201, 133);
        let click = [(WM_MOUSEMOVE, 0, at), (WM_LBUTTONDOWN, 1, at), (WM_LBUTTONUP, 0, at)];
        assert_eq!(
            run(OverlayKind::Color, click.to_vec()),
            Some(OverlayPick::Color { x: 201, y: 133, format: ColorFormat::Hex })
        );
        let mut tab_click = vec![(WM_KEYDOWN, VK_TAB as usize, (0, 0))];
        tab_click.extend(click);
        assert_eq!(
            run(OverlayKind::Color, tab_click),
            Some(OverlayPick::Color { x: 201, y: 133, format: ColorFormat::Rgb })
        );
        assert_eq!(
            run(
                OverlayKind::Region,
                vec![
                    (WM_LBUTTONDOWN, 1, (200, 150)),
                    (WM_MOUSEMOVE, 1, (100, 60)),
                    (WM_LBUTTONUP, 0, (50, 30)),
                ]
            ),
            Some(OverlayPick::Region(SelectedRegion { x: 50, y: 30, width: 150, height: 120 }))
        );
        assert_eq!(run(OverlayKind::Color, vec![(WM_KEYDOWN, VK_ESCAPE as usize, (0, 0))]), None);
        assert_eq!(run(OverlayKind::Region, vec![(WM_RBUTTONUP, 0, (9, 9))]), None);
    }

    #[test]
    fn crop_rgba_region_extracts_exact_pixels() {
        let img = RgbaImage::from_fn(40, 30, |x, y| Rgba([x as u8, y as u8, 200, 255]));
        let cropped = crop_rgba_region(&img, &SelectedRegion { x: 10, y: 5, width: 12, height: 8 }).unwrap();
        assert_eq!(cropped.width(), 12);
        assert_eq!(cropped.height(), 8);
        assert_eq!(*cropped.get_pixel(0, 0), Rgba([10, 5, 200, 255]));
        assert_eq!(*cropped.get_pixel(11, 7), Rgba([21, 12, 200, 255]));
    }
}
