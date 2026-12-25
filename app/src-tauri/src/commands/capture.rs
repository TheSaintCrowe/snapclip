use super::in_background;
use super::popups::{show_capture_popup, show_notice};
use super::recording::record_blocking;
use super::screen_tools::{perform_color_pick, perform_ocr_capture};
use crate::capture::{capture_active_monitor, capture_active_window, wait_delay, CaptureMode};
use crate::clipboard::{copy_file_to_clipboard, copy_rgba_to_clipboard};
use crate::history::{save_capture_to_history, CaptureKind, HistoryItem};
use crate::hotkeys::Tool;
use crate::main_window;
use crate::redact::encode_rgba_to_png;
use crate::region_overlay;
use crate::scroll_capture::{capture_scrolling_area, ScrollEnd, MIN_SCROLL_AREA_HEIGHT};
use crate::session::CaptureSession;
use crate::settings::AppSettings;
use crate::state::{current_settings, PendingMainIntent};
use crate::toast::ToastCapturePayload;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, Emitter};

pub(super) const CAPTURE_RUNNING: &str = "Another capture is still running";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResponse {
    pub item: HistoryItem,
    pub data_url: String,
    pub copied_to_clipboard: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRequest {
    pub mode: CaptureMode,
    pub delay_secs: u8,
}

#[tauri::command]
pub async fn capture_screen(app: AppHandle, req: CaptureRequest) -> Result<Option<CaptureResponse>, String> {
    in_background(move || {
        let settings = current_settings(&app)?;
        let session = CaptureSession::begin(&app, true).ok_or(CAPTURE_RUNNING)?;
        let res = perform_screen_capture(&settings, &req, true)?;
        drop(session);
        if let (Some(res), "popup") = (&res, settings.after_capture_action.as_str()) {
            show_capture_popup(&app, res);
        }
        Ok(res)
    })
    .await
}

#[tauri::command]
pub async fn start_scroll_capture(app: AppHandle) -> Result<Option<CaptureResponse>, String> {
    in_background(move || {
        let settings = current_settings(&app)?;
        let _session = CaptureSession::begin(&app, true).ok_or(CAPTURE_RUNNING)?;
        perform_scroll_capture(&app, &settings)
    })
    .await
}

pub(crate) fn run_tool_blocking(app: &AppHandle, tool: Tool) {
    if tool == Tool::Record {
        return record_blocking(app, false);
    }
    let Some(session) = CaptureSession::begin(app, false) else {
        return;
    };
    let outcome = run_tool_in_session(app, tool);
    drop(session);
    if let Err(e) = outcome {
        show_notice(app, &format!("{} didn't work", tool.label()), Some(e));
    }
}

fn run_tool_in_session(app: &AppHandle, tool: Tool) -> Result<(), String> {
    let settings = current_settings(app)?;
    let mode = match tool {
        Tool::Region => CaptureMode::Region,
        Tool::Window => CaptureMode::Window,
        Tool::Monitor => CaptureMode::Monitor,
        Tool::Record => return Ok(()),
        Tool::Ocr => return perform_ocr_capture(app).map(|_| ()),
        Tool::Color => return perform_color_pick(app).map(|_| ()),
        Tool::Scroll => {
            if let Some(res) = perform_scroll_capture(app, &settings)? {
                if settings.after_capture_action == "editor" {
                    main_window::open_with(app, PendingMainIntent::capture(toast_payload_for(&res)));
                }
            }
            return Ok(());
        }
    };
    let req = CaptureRequest { mode, delay_secs: 0 };
    let Some(res) = perform_screen_capture(&settings, &req, false)? else {
        return Ok(());
    };
    if settings.after_capture_action == "editor" {
        main_window::open_with(app, PendingMainIntent::capture(toast_payload_for(&res)));
    } else {
        show_capture_popup(app, &res);
    }
    let _ = app.emit("snapclip:history-updated", &res.item);
    Ok(())
}

fn perform_screen_capture(
    settings: &AppSettings,
    req: &CaptureRequest,
    from_app: bool,
) -> Result<Option<CaptureResponse>, String> {
    wait_delay(req.delay_secs);
    let (img, label) = match req.mode {
        CaptureMode::Region => match region_overlay::select_region_interactive()? {
            Some(cropped) => (cropped, "region"),
            None => return Ok(None),
        },
        CaptureMode::Window => (capture_active_window(from_app)?, "window"),
        CaptureMode::Monitor => (capture_active_monitor()?, "monitor"),
    };
    store_capture(settings, &img, label).map(Some)
}

fn perform_scroll_capture(
    app: &AppHandle,
    settings: &AppSettings,
) -> Result<Option<CaptureResponse>, String> {
    let hint = "Drag a box over the part that scrolls \u{00B7} Esc stops it at any time";
    let Some(rect) = region_overlay::select_region_rect(hint)? else {
        return Ok(None);
    };
    if rect.height < MIN_SCROLL_AREA_HEIGHT {
        return Err("That area is too low to scroll. Drag a taller box".to_string());
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
    let (img, end) = capture_scrolling_area(rect)?;
    let res = store_capture(settings, &img, "scroll")?;
    let _ = app.emit("snapclip:history-updated", &res.item);

    match end {
        ScrollEnd::DidNotMove => {
            show_notice(app, "That area didn't scroll", Some("Saved what was visible".to_string()))
        }
        ScrollEnd::LostTrack => show_notice(
            app,
            "Scroll capture stopped early",
            Some("Lost track of the page. Saved up to there".to_string()),
        ),
        ScrollEnd::Bottom | ScrollEnd::Stopped | ScrollEnd::LimitReached => {
            if settings.after_capture_action == "popup" {
                show_capture_popup(app, &res);
            }
        }
    }
    Ok(Some(res))
}

fn store_capture(
    settings: &AppSettings,
    img: &image::RgbaImage,
    label: &str,
) -> Result<CaptureResponse, String> {
    let png_bytes = encode_rgba_to_png(img)?;
    let copied = settings.auto_copy_on_capture && copy_rgba_to_clipboard(img).is_ok();
    let item = save_capture_to_history(
        Path::new(&settings.captures_dir),
        label,
        CaptureKind::Png,
        img.width(),
        img.height(),
        &png_bytes,
        settings.retention_cap,
    )?;
    Ok(CaptureResponse {
        item,
        data_url: format!("data:image/png;base64,{}", B64.encode(&png_bytes)),
        copied_to_clipboard: copied,
    })
}

pub(super) fn show_file_result(
    app: &AppHandle,
    settings: &AppSettings,
    item: HistoryItem,
    preview: impl Fn(&Path) -> Result<String, String>,
) -> Result<(), String> {
    let path = Path::new(&item.path);
    let copied = settings.auto_copy_on_capture && copy_file_to_clipboard(path).is_ok();
    let data_url = preview(path)?;
    let res = CaptureResponse { item, data_url, copied_to_clipboard: copied };
    let _ = app.emit("snapclip:history-updated", &res.item);
    if settings.after_capture_action == "editor" {
        main_window::open_with(app, PendingMainIntent::capture(toast_payload_for(&res)));
    } else {
        show_capture_popup(app, &res);
    }
    Ok(())
}

pub(super) fn toast_payload_for(res: &CaptureResponse) -> ToastCapturePayload {
    ToastCapturePayload {
        id: res.item.id.clone(),
        filename: res.item.filename.clone(),
        path: res.item.path.clone(),
        width: res.item.width,
        height: res.item.height,
        size_bytes: res.item.byte_size,
        preview_data_url: res.data_url.clone(),
        copied_to_clipboard: res.copied_to_clipboard,
        kind: res.item.kind.clone(),
    }
}
