pub mod audio;
pub mod capture;
pub mod clipboard;
pub mod commands;
pub mod eyedropper;
pub mod files;
pub mod gif_encoder;
pub mod history;
pub mod hotkeys;
pub mod main_window;
pub mod ocr;
pub mod paths;
pub mod pin;
pub mod recorder;
pub mod redact;
pub mod region_overlay;
pub mod screen_grab;
pub mod scroll_capture;
pub mod session;
pub mod settings;
pub mod state;
pub mod thumbnails;
pub mod toast;
pub mod tray;
pub mod video;
pub mod win_integration;
pub mod window_thread;
pub mod yuv;

use hotkeys::Tool;
use paths::canonicalize_clean;
use settings::AppSettings;
use state::SnapClipState;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);
static HOTKEYS_PAUSED: AtomicBool = AtomicBool::new(false);

pub fn quit(app: &AppHandle) {
    ALLOW_EXIT.store(true, Ordering::SeqCst);
    win_integration::stop_snipping_tool_hook();
    let app = app.clone();
    std::thread::spawn(move || {
        recorder::finish_before_quitting();
        app.exit(0);
    });
}

pub fn run_tool(app: &AppHandle, tool: Tool) {
    if HOTKEYS_PAUSED.load(Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || commands::capture::run_tool_blocking(&app, tool));
}

pub fn pause_hotkeys(app: &AppHandle, paused: bool) {
    if HOTKEYS_PAUSED.swap(paused, Ordering::SeqCst) == paused {
        return;
    }
    if paused {
        let _ = app.global_shortcut().unregister_all();
    } else if let Ok(settings) = state::current_settings(app) {
        hotkeys::register(app, &settings.hotkeys);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !win_integration::ensure_single_instance_or_restore() {
        return;
    }

    let state = SnapClipState::load();
    let initial = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| AppSettings::default_for_dir(&paths::default_captures_dir()));

    let tray_arg = std::env::args().any(|a| a == "--tray" || a == "--background");
    let start_hidden = tray_arg || initial.start_minimized_to_tray;

    let app = tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if let Some(tool) = hotkeys::tool_for(app, shortcut) {
                        run_tool(app, tool);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            if let Ok(clean_dir) = canonicalize_clean(Path::new(&initial.captures_dir)) {
                let _ = app.asset_protocol_scope().allow_directory(&clean_dir, true);
            }

            win_integration::start_single_instance_wake_listener(app.handle().clone());
            #[cfg(windows)]
            {
                let handle = app.handle().clone();
                win_integration::listen_for_quit(move || quit(&handle));
            }

            if start_hidden {
                main_window::hide_to_tray(app.handle());
            } else {
                main_window::show(app.handle(), true);
            }

            if initial.replace_snipping_tool {
                let _ = win_integration::set_snipping_tool_replacement(true, Some(app.handle().clone()));
            }

            hotkeys::register(app.handle(), &initial.hotkeys);

            tray::ensure(app.handle(), &initial);

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { .. } => {
                let _ = window;
            }
            tauri::WindowEvent::Destroyed => {
                let app = window.app_handle();
                if window.label() == "main" {
                    pause_hotkeys(app, false);
                } else if let Some(id) = window.label().strip_prefix("pin-") {
                    if let Ok(mut pins) = app.state::<SnapClipState>().pinned_items.lock() {
                        pins.remove(id);
                    }
                }
                if ALLOW_EXIT.load(Ordering::SeqCst) {
                    win_integration::stop_snipping_tool_hook();
                } else {
                    win_integration::trim_idle_working_set(window.app_handle());
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::capture::capture_screen,
            commands::export::export_annotated_png,
            commands::recording::start_recording,
            commands::recording::get_recording_state,
            commands::recording::recording_action,
            commands::export::export_gif,
            commands::export::cancel_gif_export,
            commands::export::export_trim,
            commands::export::cancel_trim_export,
            commands::history::list_history,
            commands::history::remove_history_item,
            commands::history::load_history_capture,
            commands::history::load_history_thumbnail,
            commands::history::copy_history_file,
            commands::history::reveal_in_explorer,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::set_snipping_tool_replacement,
            commands::settings::get_snipping_tool_status,
            commands::settings::set_start_with_windows,
            commands::settings::set_show_tray_icon,
            commands::windows::quit_app,
            commands::settings::pick_save_folder,
            commands::windows::set_always_on_top,
            commands::windows::hide_to_tray,
            commands::windows::take_pending_main_intent,
            commands::popups::get_pending_toast_capture,
            commands::popups::dismiss_capture_toast,
            commands::popups::open_capture_in_editor,
            commands::popups::save_capture_from_toast,
            commands::windows::create_pin_window,
            commands::windows::get_pinned_capture,
            commands::windows::close_pin_window,
            commands::screen_tools::run_color_pick,
            commands::settings::pause_hotkeys,
            commands::settings::get_refused_hotkeys,
            commands::screen_tools::run_ocr_capture,
            commands::popups::get_pending_micro_toast,
            commands::popups::dismiss_micro_toast,
            commands::capture::start_scroll_capture,
        ])
        .build(tauri::generate_context!())
        .expect("error while building SnapClip");

    app.run(|_app, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            if !ALLOW_EXIT.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}
