use crate::history::CaptureKind;
use crate::state::SnapClipState;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const TOAST_WIDTH: i32 = 320;
pub const TOAST_HEIGHT: i32 = 210;
pub const MICRO_TOAST_WIDTH: i32 = 320;
pub const MICRO_TOAST_HEIGHT: i32 = 84;
pub const TOAST_MARGIN: i32 = 16;
pub const FALLBACK_TASKBAR_HEIGHT: i32 = 48;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastCapturePayload {
    pub id: String,
    pub filename: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub preview_data_url: String,
    pub copied_to_clipboard: bool,
    pub kind: CaptureKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum MicroToastPayload {
    #[serde(rename_all = "camelCase")]
    Color { hex: String, rgb: String, hsl: String, copied_value: String },
    #[serde(rename_all = "camelCase")]
    Ocr { text: String, preview: String },
    #[serde(rename_all = "camelCase")]
    Notice { title: String, subtitle: Option<String> },
}

pub fn compute_toast_position(
    work_x: i32,
    work_y: i32,
    work_w: i32,
    work_h: i32,
    toast_w: i32,
    toast_h: i32,
    margin: i32,
) -> (i32, i32) {
    let x = (work_x + work_w - toast_w - margin).max(work_x);
    let y = (work_y + work_h - toast_h - margin).max(work_y);
    (x, y)
}

fn primary_logical_position_for_size(app: &AppHandle, width: i32, height: i32) -> (i32, i32) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor().max(0.5);
        let work = monitor.work_area();
        let work_x = (work.position.x as f64 / scale).round() as i32;
        let work_y = (work.position.y as f64 / scale).round() as i32;
        let work_w = (work.size.width as f64 / scale).round() as i32;
        let work_h = (work.size.height as f64 / scale).round() as i32;
        if work_w > 0 && work_h > 0 {
            return compute_toast_position(work_x, work_y, work_w, work_h, width, height, TOAST_MARGIN);
        }
        let pos = monitor.position();
        let sz = monitor.size();
        let sx = (pos.x as f64 / scale).round() as i32;
        let sy = (pos.y as f64 / scale).round() as i32;
        let sw = (sz.width as f64 / scale).round() as i32;
        let sh = ((sz.height as f64 / scale).round() as i32 - FALLBACK_TASKBAR_HEIGHT).max(0);
        return compute_toast_position(sx, sy, sw, sh, width, height, TOAST_MARGIN);
    }
    compute_toast_position(0, 0, 1920, 1080 - FALLBACK_TASKBAR_HEIGHT, width, height, TOAST_MARGIN)
}

fn force_show_noactivate(win: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
            };
            unsafe {
                ShowWindow(hwnd.0 as _, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd.0 as _,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = win;
    }
}

pub fn log_toast_result(context: &str, result: Result<(), String>) {
    if let Err(e) = result {
        eprintln!("[snapclip] {}: {}", context, e);
    }
}

static TOAST_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub const CAPTURE_TOAST_LABEL_PREFIX: &str = "capture-toast";
pub const MICRO_TOAST_LABEL_PREFIX: &str = "micro-toast";

pub fn is_toast_family_label(label: &str, prefix: &str) -> bool {
    label == prefix
        || label
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('-'))
            .map(|seq| !seq.is_empty() && seq.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or(false)
}

pub fn next_toast_label(prefix: &str) -> String {
    let seq = TOAST_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    format!("{}-{}", prefix, seq)
}

fn destroy_toast_family(app: &AppHandle, prefix: &str) -> usize {
    let mut n = 0;
    for (label, win) in app.webview_windows() {
        if is_toast_family_label(&label, prefix) {
            let _ = win.destroy();
            n += 1;
        }
    }
    n
}

pub fn show_capture_toast_window(app: &AppHandle, payload: ToastCapturePayload) -> Result<(), String> {
    if let Some(state) = app.try_state::<SnapClipState>() {
        if let Ok(mut guard) = state.pending_toast.lock() {
            *guard = Some(payload.clone());
        }
    }

    let (x, y) = primary_logical_position_for_size(app, TOAST_WIDTH, TOAST_HEIGHT);

    destroy_toast_family(app, CAPTURE_TOAST_LABEL_PREFIX);
    let label = next_toast_label(CAPTURE_TOAST_LABEL_PREFIX);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html?view=toast".into()))
        .title("SnapClip Preview")
        .background_color(tauri::window::Color(0x11, 0x11, 0x16, 0xFF))
        .inner_size(TOAST_WIDTH as f64, TOAST_HEIGHT as f64)
        .position(x as f64, y as f64)
        .decorations(false)
        .transparent(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .shadow(true)
        .visible(true)
        .build()
        .map_err(|e| format!("Failed to create {} window: {}", label, e))?;

    let _ = win.set_skip_taskbar(true);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    force_show_noactivate(&win);
    if let Err(e) = app.emit_to(label.as_str(), "toast-capture-ready", &payload) {
        eprintln!("[snapclip] {} payload emit failed: {}", label, e);
    }
    Ok(())
}

pub fn hide_capture_toast_window(app: &AppHandle) {
    destroy_toast_family(app, CAPTURE_TOAST_LABEL_PREFIX);
    crate::win_integration::trim_idle_working_set(app);
}

pub fn show_micro_toast_window(app: &AppHandle, payload: MicroToastPayload) -> Result<(), String> {
    if let Some(state) = app.try_state::<SnapClipState>() {
        if let Ok(mut guard) = state.pending_micro_toast.lock() {
            *guard = Some(payload.clone());
        }
    }

    let (x, y) = primary_logical_position_for_size(app, MICRO_TOAST_WIDTH, MICRO_TOAST_HEIGHT);

    destroy_toast_family(app, MICRO_TOAST_LABEL_PREFIX);
    let label = next_toast_label(MICRO_TOAST_LABEL_PREFIX);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html?view=micro-toast".into()))
        .title("SnapClip Notice")
        .background_color(tauri::window::Color(0x11, 0x11, 0x16, 0xFF))
        .inner_size(MICRO_TOAST_WIDTH as f64, MICRO_TOAST_HEIGHT as f64)
        .position(x as f64, y as f64)
        .decorations(false)
        .transparent(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .shadow(true)
        .visible(true)
        .build()
        .map_err(|e| format!("Failed to create {} window: {}", label, e))?;

    let _ = win.set_skip_taskbar(true);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    force_show_noactivate(&win);
    if let Err(e) = app.emit_to(label.as_str(), "micro-toast-ready", &payload) {
        eprintln!("[snapclip] {} payload emit failed: {}", label, e);
    }
    Ok(())
}

pub fn hide_micro_toast_window(app: &AppHandle) {
    destroy_toast_family(app, MICRO_TOAST_LABEL_PREFIX);
    crate::win_integration::trim_idle_working_set(app);
}

pub const RECORD_BAR_LABEL: &str = "record-bar";
const RECORD_BAR_SIZE: (f64, f64) = (440.0, 52.0);

pub fn show_record_bar(app: &AppHandle, area: &crate::capture::CaptureRect) -> Result<(), String> {
    hide_record_bar(app);
    let middle = (area.x + area.width as i32 / 2, area.y + area.height as i32 / 2);
    let screen = crate::capture::monitor_rect_at(middle.0, middle.1)
        .map(|m| (m.x, m.y, m.x + m.width as i32, m.y + m.height as i32))
        .unwrap_or((area.x, area.y, area.x + area.width as i32, area.y + area.height as i32));
    let win = WebviewWindowBuilder::new(
        app,
        RECORD_BAR_LABEL,
        WebviewUrl::App("index.html?view=record-bar".into()),
    )
    .title("SnapClip Recording")
    .background_color(tauri::window::Color(0x11, 0x11, 0x16, 0xFF))
    .inner_size(RECORD_BAR_SIZE.0, RECORD_BAR_SIZE.1)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focusable(false)
    .focused(false)
    .shadow(true)
    .visible(false)
    .content_protected(true)
    .build()
    .map_err(|e| format!("The recording bar could not open: {}", e))?;
    let _ = win.set_position(tauri::PhysicalPosition::new(middle.0, middle.1));
    let scale = win.scale_factor().unwrap_or(1.0);
    let px = |v: f64| (v * scale).round() as i32;
    let size = (px(RECORD_BAR_SIZE.0), px(RECORD_BAR_SIZE.1));
    let _ = win.set_size(tauri::PhysicalSize::new(size.0 as u32, size.1 as u32));
    let (x, y) = crate::recorder::place_bar(area, size, screen);
    let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    force_show_noactivate(&win);
    Ok(())
}

pub fn hide_record_bar(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(RECORD_BAR_LABEL) {
        let _ = win.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_toast_position_standard_1080p_above_taskbar() {
        let (x, y) = compute_toast_position(0, 0, 1920, 1032, 320, 210, 16);
        assert_eq!(x, 1584);
        assert_eq!(y, 806);
    }

    #[test]
    fn compute_toast_position_micro_toast_320x84() {
        let (x, y) = compute_toast_position(0, 0, 1920, 1032, MICRO_TOAST_WIDTH, MICRO_TOAST_HEIGHT, 16);
        assert_eq!(x, 1584);
        assert_eq!(y, 932);
    }

    #[test]
    fn compute_toast_position_handles_offset_work_area() {
        let (x, y) = compute_toast_position(100, 40, 1600, 900, 320, 210, 16);
        assert_eq!(x, 1364);
        assert_eq!(y, 714);
    }

    #[test]
    fn compute_toast_position_clamps_to_origin_on_tiny_display() {
        let (x, y) = compute_toast_position(50, 20, 200, 150, 320, 210, 16);
        assert_eq!(x, 50);
        assert_eq!(y, 20);
    }

    #[test]
    fn sequenced_toast_labels_match_their_family_prefix() {
        assert!(is_toast_family_label("capture-toast", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label("capture-toast-1", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label("capture-toast-42", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label("micro-toast", MICRO_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label("micro-toast-7", MICRO_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("micro-toast-7", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("capture-toast-1", MICRO_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("main", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("pin-abc", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("capture-toast-", CAPTURE_TOAST_LABEL_PREFIX));
        assert!(!is_toast_family_label("capture-toast-x", CAPTURE_TOAST_LABEL_PREFIX));
    }

    #[test]
    fn next_toast_label_is_fresh_and_monotonic() {
        let a = next_toast_label(CAPTURE_TOAST_LABEL_PREFIX);
        let b = next_toast_label(CAPTURE_TOAST_LABEL_PREFIX);
        let c = next_toast_label(MICRO_TOAST_LABEL_PREFIX);
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert!(is_toast_family_label(&a, CAPTURE_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label(&b, CAPTURE_TOAST_LABEL_PREFIX));
        assert!(is_toast_family_label(&c, MICRO_TOAST_LABEL_PREFIX));
        let seq = |l: &str| l.rsplit('-').next().unwrap().parse::<u64>().unwrap();
        assert!(seq(&a) < seq(&b) && seq(&b) < seq(&c));
    }
}
