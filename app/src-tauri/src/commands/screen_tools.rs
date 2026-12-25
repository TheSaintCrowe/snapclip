use super::capture::CAPTURE_RUNNING;
use super::in_background;
use super::popups::{show_micro, show_notice};
use crate::clipboard::copy_text_to_clipboard;
use crate::eyedropper::sample_color_info;
use crate::ocr::{run_windows_ocr_on_png, truncate_ocr_preview};
use crate::redact::encode_rgba_to_png;
use crate::region_overlay;
use crate::session::CaptureSession;
use crate::toast::MicroToastPayload;
use serde::Serialize;
use tauri::AppHandle;

#[tauri::command]
pub async fn run_color_pick(app: AppHandle) -> Result<Option<String>, String> {
    in_background(move || {
        let _session = CaptureSession::begin(&app, true).ok_or(CAPTURE_RUNNING)?;
        perform_color_pick(&app)
    })
    .await
}

pub(super) fn perform_color_pick(app: &AppHandle) -> Result<Option<String>, String> {
    let Some(([r, g, b], format)) = region_overlay::pick_color_interactive()? else {
        return Ok(None);
    };
    let info = sample_color_info(r, g, b);
    let copied_value = format.write(r, g, b);
    copy_text_to_clipboard(&copied_value)?;
    show_micro(
        app,
        MicroToastPayload::Color {
            hex: info.hex,
            rgb: info.rgb,
            hsl: info.hsl,
            copied_value: copied_value.clone(),
        },
    );
    Ok(Some(copied_value))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResponse {
    pub text: String,
    pub preview: String,
    pub copied: bool,
}

#[tauri::command]
pub async fn run_ocr_capture(app: AppHandle) -> Result<Option<OcrResponse>, String> {
    in_background(move || {
        let _session = CaptureSession::begin(&app, true).ok_or(CAPTURE_RUNNING)?;
        perform_ocr_capture(&app)
    })
    .await
}

pub(super) fn perform_ocr_capture(app: &AppHandle) -> Result<Option<OcrResponse>, String> {
    let Some(img) = region_overlay::select_region_interactive()? else {
        return Ok(None);
    };
    let text = run_windows_ocr_on_png(&encode_rgba_to_png(&img)?)?;
    if text.is_empty() {
        show_notice(app, "No text detected", Some("Try dragging tightly around clear text".to_string()));
        return Ok(Some(OcrResponse { text: String::new(), preview: String::new(), copied: false }));
    }
    copy_text_to_clipboard(&text)?;
    let preview = truncate_ocr_preview(&text, 120);
    show_micro(app, MicroToastPayload::Ocr { text: text.clone(), preview: preview.clone() });
    Ok(Some(OcrResponse { text, preview, copied: true }))
}
