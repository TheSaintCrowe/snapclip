use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};

static PIN_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedCapturePayload {
    pub id: String,
    pub name: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

pub fn compute_pin_window_size(img_w: u32, img_h: u32) -> (f64, f64) {
    let w = (img_w.max(1)) as f64;
    let h = (img_h.max(1)) as f64;
    let max_w = 560.0;
    let max_h = 420.0;
    let scale = (max_w / w).min(max_h / h).min(1.0);
    let out_w = (w * scale).clamp(200.0, max_w).round();
    let out_h = (h * scale).clamp(130.0, max_h).round();
    (out_w, out_h)
}

pub fn spawn_pinned_window(app: &AppHandle, payload: &PinnedCapturePayload) -> Result<String, String> {
    let seq = PIN_SEQ.fetch_add(1, Ordering::Relaxed);
    let label = format!("pin-{}", payload.id);
    let (win_w, win_h) = compute_pin_window_size(payload.width, payload.height);
    let stagger = ((seq % 8) as f64) * 28.0;
    let pos_x = 120.0 + stagger;
    let pos_y = 96.0 + stagger;

    let url = format!("index.html?view=pin&id={}", payload.id);
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title(format!("SnapClip Pin — {}", payload.name))
        .inner_size(win_w, win_h)
        .min_inner_size(160.0, 100.0)
        .position(pos_x, pos_y)
        .decorations(false)
        .transparent(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .shadow(true)
        .visible(true)
        .build()
        .map_err(|e| format!("Failed to create pinned window '{}': {}", label, e))?;

    let _ = win.set_skip_taskbar(true);
    let _ = win.set_always_on_top(true);
    Ok(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_window_size_clamps_and_preserves_aspect_ratio() {
        let (w, h) = compute_pin_window_size(1920, 1080);
        assert_eq!(w, 560.0);
        assert_eq!(h, 315.0);

        let (sw, sh) = compute_pin_window_size(120, 80);
        assert_eq!(sw, 200.0);
        assert_eq!(sh, 130.0);
    }
}
