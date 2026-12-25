use super::capture::{toast_payload_for, CaptureResponse};
use super::in_background;
use crate::files::copy_file_atomic;
use crate::history::{load_index, CaptureKind};
use crate::main_window;
use crate::paths::{canonicalize_clean, validate_child_file, validate_export_path};
use crate::state::{current_settings, PendingMainIntent, SnapClipState};
use crate::thumbnails::video_poster;
use crate::toast::{self, MicroToastPayload, ToastCapturePayload};
use crate::window_thread;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Manager, State};

pub(super) fn show_notice(app: &AppHandle, title: &str, subtitle: Option<String>) {
    show_micro(app, MicroToastPayload::Notice { title: title.to_string(), subtitle });
}

pub(super) fn show_micro(app: &AppHandle, payload: MicroToastPayload) {
    let app = app.clone();
    window_thread::run(move || {
        toast::log_toast_result("small notice failed to open", toast::show_micro_toast_window(&app, payload))
    });
}

pub(super) fn show_capture_popup(app: &AppHandle, res: &CaptureResponse) {
    let payload = toast_payload_for(res);
    let app = app.clone();
    window_thread::run(move || {
        toast::log_toast_result(
            "capture popup failed to open",
            toast::show_capture_toast_window(&app, payload),
        )
    });
}

#[tauri::command]
pub fn get_pending_toast_capture(
    state: State<'_, SnapClipState>,
) -> Result<Option<ToastCapturePayload>, String> {
    let guard = state.pending_toast.lock().map_err(|_| "Toast lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn dismiss_capture_toast(app: AppHandle) {
    window_thread::run(move || {
        window_thread::pause(15);
        toast::hide_capture_toast_window(&app);
    });
}

#[tauri::command]
pub async fn open_capture_in_editor(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    capture_id: String,
) -> Result<(), String> {
    let payload = {
        let pending = state.pending_toast.lock().map_err(|_| "Toast lock poisoned".to_string())?.clone();
        if let Some(p) = pending.filter(|p| p.id == capture_id) {
            p
        } else {
            let dir = state.captures_dir()?;
            let idx = load_index(Path::new(&dir));
            let item = idx
                .items
                .into_iter()
                .find(|it| it.id == capture_id)
                .ok_or_else(|| format!("Capture '{}' not found", capture_id))?;
            let valid = validate_child_file(Path::new(&dir), Path::new(&item.path))?;
            let preview_data_url = if item.kind == CaptureKind::Mp4 {
                video_poster(&valid)?
            } else {
                let bytes = fs::read(&valid).map_err(|e| format!("Failed to read capture: {}", e))?;
                format!("data:image/{};base64,{}", item.kind.extension(), B64.encode(&bytes))
            };
            ToastCapturePayload {
                id: item.id,
                filename: item.filename,
                path: item.path,
                width: item.width,
                height: item.height,
                size_bytes: item.byte_size,
                preview_data_url,
                copied_to_clipboard: false,
                kind: item.kind,
            }
        }
    };

    let app_for_toast = app.clone();
    window_thread::run(move || {
        window_thread::pause(30);
        toast::hide_capture_toast_window(&app_for_toast);
        window_thread::pause(40);
    });
    main_window::open_with(&app, PendingMainIntent::capture(payload));
    Ok(())
}

#[tauri::command]
pub async fn save_capture_from_toast(app: AppHandle, capture_id: String) -> Result<Option<String>, String> {
    in_background(move || save_from_popup(&app, &capture_id)).await
}

fn save_from_popup(app: &AppHandle, capture_id: &str) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let dir = current_settings(app)?.captures_dir;
    let item = load_index(Path::new(&dir))
        .items
        .into_iter()
        .find(|it| it.id == capture_id)
        .ok_or_else(|| format!("Capture '{}' not found", capture_id))?;
    let valid_src = validate_child_file(Path::new(&dir), Path::new(&item.path))?;

    let ext = item.kind.extension();
    let Some(dest) = app
        .dialog()
        .file()
        .set_file_name(&item.filename)
        .add_filter(ext.to_uppercase(), &[ext])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let dest_path = dest.into_path().map_err(|e| format!("Invalid save path: {}", e))?;
    let valid_dest = validate_export_path(&dest_path)?;
    if canonicalize_clean(&valid_dest).is_ok_and(|same| same == valid_src) {
        return Ok(Some(valid_dest.to_string_lossy().to_string()));
    }
    copy_file_atomic(&valid_src, &valid_dest)?;

    let still_shown = app
        .state::<SnapClipState>()
        .pending_toast
        .lock()
        .map(|p| p.as_ref().is_some_and(|p| p.id == capture_id))
        .unwrap_or(false);
    if still_shown {
        let app = app.clone();
        window_thread::run(move || {
            window_thread::pause(15);
            toast::hide_capture_toast_window(&app);
        });
    }
    Ok(Some(valid_dest.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn get_pending_micro_toast(state: State<'_, SnapClipState>) -> Result<Option<MicroToastPayload>, String> {
    let guard = state.pending_micro_toast.lock().map_err(|_| "Micro-toast lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn show_micro_toast(app: AppHandle, payload: MicroToastPayload) -> Result<(), String> {
    window_thread::run(move || {
        toast::log_toast_result(
            "micro-toast failed to open from show_micro_toast",
            toast::show_micro_toast_window(&app, payload),
        )
    });
    Ok(())
}

#[tauri::command]
pub fn dismiss_micro_toast(app: AppHandle) {
    window_thread::run(move || {
        window_thread::pause(15);
        toast::hide_micro_toast_window(&app);
    });
}
