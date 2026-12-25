use crate::main_window;
use crate::pin::{self, PinnedCapturePayload};
use crate::state::{PendingMainIntent, SnapClipState};
use crate::win_integration;
use crate::window_thread;
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn set_always_on_top(app: AppHandle, pinned: bool) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("main") {
        win.set_always_on_top(pinned).map_err(|e| format!("Failed to toggle pin: {}", e))?;
    }
    Ok(pinned)
}

#[tauri::command]
pub fn hide_to_tray(app: AppHandle) {
    window_thread::run(move || {
        window_thread::pause(15);
        main_window::hide_to_tray(&app);
    });
}

#[tauri::command]
pub fn take_pending_main_intent(
    state: State<'_, SnapClipState>,
) -> Result<Option<PendingMainIntent>, String> {
    let mut guard = state.pending_main_intent.lock().map_err(|_| "Main intent lock poisoned".to_string())?;
    Ok(guard.take())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::quit(&app);
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePinRequest {
    pub id: Option<String>,
    pub name: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
pub async fn create_pin_window(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    req: CreatePinRequest,
) -> Result<String, String> {
    let id = req.id.unwrap_or_else(|| {
        let ts = chrono::Local::now().timestamp_millis();
        format!("p-{}", ts)
    });
    let unique_id = {
        let guard = state.pinned_items.lock().map_err(|_| "Pinned items lock poisoned".to_string())?;
        if guard.contains_key(&id) {
            format!("{}-{}", id, guard.len() + 1)
        } else {
            id
        }
    };
    let payload = PinnedCapturePayload {
        id: unique_id.clone(),
        name: req.name,
        data_url: req.data_url,
        width: req.width,
        height: req.height,
    };
    {
        let mut guard = state.pinned_items.lock().map_err(|_| "Pinned items lock poisoned".to_string())?;
        guard.insert(unique_id.clone(), payload.clone());
    }
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let app_for_pin = app.clone();
    window_thread::run(move || {
        let _ = tx.send(pin::spawn_pinned_window(&app_for_pin, &payload));
    });
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|e| format!("Pin window task failed: {}", e))?
        .map_err(|e| format!("Pin window task dropped: {}", e))??;
    Ok(unique_id)
}

#[tauri::command]
pub fn get_pinned_capture(
    state: State<'_, SnapClipState>,
    id: String,
) -> Result<Option<PinnedCapturePayload>, String> {
    let guard = state.pinned_items.lock().map_err(|_| "Pinned items lock poisoned".to_string())?;
    Ok(guard.get(&id).cloned())
}

#[tauri::command]
pub fn close_pin_window(app: AppHandle, state: State<'_, SnapClipState>, id: String) -> Result<(), String> {
    if let Ok(mut guard) = state.pinned_items.lock() {
        guard.remove(&id);
    }
    let label = format!("pin-{}", id);
    window_thread::run(move || {
        window_thread::pause(15);
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.close();
        }
        win_integration::trim_idle_working_set(&app);
    });
    Ok(())
}
