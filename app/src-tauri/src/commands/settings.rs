use super::in_background;
use crate::files::write_json_atomic;
use crate::hotkeys;
use crate::paths::{app_config_dir, canonicalize_clean};
use crate::settings::AppSettings;
use crate::state::{current_settings, SnapClipState};
use crate::tray;
use crate::win_integration::{self, SnippingToolStatus};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_settings(state: State<'_, SnapClipState>) -> Result<AppSettings, String> {
    state.settings()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    next: AppSettings,
) -> Result<AppSettings, String> {
    persist_settings(&app, &state, next)
}

pub(super) fn persist_settings(
    app: &AppHandle,
    state: &State<'_, SnapClipState>,
    mut next: AppSettings,
) -> Result<AppSettings, String> {
    let before = current_settings(app)?;
    let new_hotkeys = next.hotkeys != before.hotkeys;
    if new_hotkeys {
        hotkeys::parse_all(&next.hotkeys)?;
    }
    let dir_path = PathBuf::from(&next.captures_dir);
    fs::create_dir_all(&dir_path).map_err(|e| format!("Cannot create captures dir: {}", e))?;
    let clean_dir = canonicalize_clean(&dir_path)?;
    let _ = app.asset_protocol_scope().allow_directory(&clean_dir, true);

    next.captures_dir = clean_dir.to_string_lossy().to_string();
    next.default_gif_fps = next.default_gif_fps.clamp(5, 24);
    next.record_fps = if next.record_fps <= 30 { 30 } else { 60 };
    next.default_blur_strength = next.default_blur_strength.clamp(12, 64);
    if next.after_capture_action != "popup" && next.after_capture_action != "editor" {
        next.after_capture_action = "popup".to_string();
    }

    if new_hotkeys {
        let refused = hotkeys::register(app, &next.hotkeys);
        let taken = refused.iter().find(|t| t.combo(&next.hotkeys) != t.combo(&before.hotkeys));
        if let Some(tool) = taken {
            hotkeys::register(app, &before.hotkeys);
            return Err(format!("{} is already used by another program", tool.combo(&next.hotkeys)));
        }
    }

    if (next.start_with_windows, next.start_minimized_to_tray)
        != (before.start_with_windows, before.start_minimized_to_tray)
        && (next.start_with_windows || before.start_with_windows)
    {
        let exe = std::env::current_exe().map_err(|e| format!("Cannot find SnapClip: {}", e))?;
        win_integration::set_start_with_windows(next.start_with_windows, &exe, next.start_minimized_to_tray)?;
    }

    if new_hotkeys {
        tray::remove(app);
    }
    tray::ensure(app, &next);

    let cfg_path = app_config_dir().join("settings.json");
    write_json_atomic(&cfg_path, &next)?;

    let mut guard = state.settings.lock().map_err(|_| "Settings lock poisoned".to_string())?;
    *guard = next.clone();
    Ok(next)
}

#[tauri::command]
pub fn set_snipping_tool_replacement(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    enabled: bool,
) -> Result<SnippingToolStatus, String> {
    let status = win_integration::set_snipping_tool_replacement(enabled, Some(app.clone()))?;
    let mut current = state.settings()?;
    current.replace_snipping_tool = enabled;
    persist_settings(&app, &state, current)?;
    Ok(status)
}

#[tauri::command]
pub fn get_snipping_tool_status(state: State<'_, SnapClipState>) -> Result<SnippingToolStatus, String> {
    let enabled =
        state.settings.lock().map_err(|_| "Settings lock poisoned".to_string())?.replace_snipping_tool;
    Ok(win_integration::get_snipping_tool_status(enabled))
}

#[tauri::command]
pub fn set_start_with_windows(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    enabled: bool,
) -> Result<bool, String> {
    let mut next = current_settings(&app)?;
    next.start_with_windows = enabled;
    Ok(persist_settings(&app, &state, next)?.start_with_windows)
}

#[tauri::command]
pub fn set_show_tray_icon(
    app: AppHandle,
    state: State<'_, SnapClipState>,
    enabled: bool,
) -> Result<AppSettings, String> {
    let mut next = state.settings()?;
    next.show_tray_icon = enabled;
    persist_settings(&app, &state, next)
}

#[tauri::command]
pub fn pause_hotkeys(app: AppHandle, paused: bool) -> Result<(), String> {
    crate::pause_hotkeys(&app, paused);
    Ok(())
}

#[tauri::command]
pub fn get_refused_hotkeys(state: State<'_, SnapClipState>) -> Vec<String> {
    state.refused_hotkeys.lock().map(|r| r.iter().map(|t| t.id().to_string()).collect()).unwrap_or_default()
}

#[tauri::command]
pub async fn pick_save_folder(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    in_background(move || {
        let current_dir = current_settings(&app)?.captures_dir;
        let mut dialog = app.dialog().file().set_directory(&current_dir);
        if let Some(main) = app.get_webview_window("main") {
            dialog = dialog.set_parent(&main);
        }
        let Some(folder) = dialog.blocking_pick_folder() else {
            return Ok(None);
        };
        let picked = folder.into_path().map_err(|e| format!("Invalid folder path: {}", e))?;
        let mut next = current_settings(&app)?;
        next.captures_dir = picked.to_string_lossy().to_string();
        let state = app.state::<SnapClipState>();
        persist_settings(&app, &state, next).map(|saved| Some(saved.captures_dir))
    })
    .await
}
