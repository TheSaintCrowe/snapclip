use crate::clipboard::copy_file_to_clipboard;
use crate::history::{delete_history_item, load_index, HistoryItem};
use crate::paths::validate_child_file;
use crate::state::SnapClipState;
use crate::thumbnails::{self, HistoryCapturePayload};
use std::path::Path;
use tauri::State;

#[tauri::command]
pub fn list_history(state: State<'_, SnapClipState>) -> Result<Vec<HistoryItem>, String> {
    let dir = state.captures_dir()?;
    Ok(load_index(Path::new(&dir)).items)
}

#[tauri::command]
pub fn remove_history_item(state: State<'_, SnapClipState>, id: String) -> Result<bool, String> {
    let dir = state.captures_dir()?;
    delete_history_item(Path::new(&dir), &id)
}

#[tauri::command]
pub async fn load_history_capture(
    state: State<'_, SnapClipState>,
    id: String,
) -> Result<HistoryCapturePayload, String> {
    let dir = state.captures_dir()?;
    tauri::async_runtime::spawn_blocking(move || thumbnails::load_history_capture(Path::new(&dir), &id))
        .await
        .map_err(|e| format!("History load task failed: {}", e))?
}

#[tauri::command]
pub async fn load_history_thumbnail(
    state: State<'_, SnapClipState>,
    id: String,
    max_px: Option<u32>,
) -> Result<String, String> {
    let dir = state.captures_dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        thumbnails::load_history_thumbnail(Path::new(&dir), &id, max_px)
    })
    .await
    .map_err(|e| format!("Thumbnail task failed: {}", e))?
}

#[tauri::command]
pub fn copy_history_file(state: State<'_, SnapClipState>, path: String) -> Result<(), String> {
    let dir = state.captures_dir()?;
    let valid = validate_child_file(Path::new(&dir), Path::new(&path))?;
    copy_file_to_clipboard(&valid)
}

#[tauri::command]
pub fn reveal_in_explorer(state: State<'_, SnapClipState>, path: String) -> Result<(), String> {
    let dir = state.captures_dir()?;
    let valid = validate_child_file(Path::new(&dir), Path::new(&path))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", valid.display()))
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {}", e))?;
    }
    #[cfg(not(windows))]
    {
        let _ = valid;
    }
    Ok(())
}
