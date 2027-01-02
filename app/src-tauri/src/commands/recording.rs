use super::capture::show_file_result;
use super::popups::show_notice;
use super::settings::persist_settings;
use crate::history::{move_recording_to_history, new_recording_file};
use crate::recorder::{self, BarState, Running};
use crate::region_overlay;
use crate::session::CaptureSession;
use crate::state::{current_settings, SnapClipState};
use crate::thumbnails::video_poster;
use crate::toast;
use crate::window_thread;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn start_recording(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || record_blocking(&app, true));
}

#[tauri::command]
pub fn get_recording_state() -> Option<BarState> {
    recorder::bar_state()
}

#[tauri::command]
pub fn recording_action(action: String) -> Option<BarState> {
    recorder::bar_action(&action);
    recorder::bar_state()
}

pub(super) fn record_blocking(app: &AppHandle, from_app: bool) {
    match recorder::press_main_button() {
        Running::MovedOn => return,
        Running::Saving => {
            show_notice(app, "Still saving the last video", Some("Try again in a moment".to_string()));
            return;
        }
        Running::Nothing => {}
    }
    let Some(session) = CaptureSession::begin(app, from_app) else {
        return;
    };
    if let Err(e) = record(app, session) {
        show_notice(app, "Record Video didn't work", Some(e));
    }
}

fn record(app: &AppHandle, session: CaptureSession) -> Result<(), String> {
    let settings = current_settings(app)?;
    let hint =
        "Drag a box over what you want to record \u{00B7} Click for the whole screen \u{00B7} Esc cancels";
    let Some(rect) = region_overlay::select_region_or_screen(hint)? else {
        return Ok(());
    };
    if rect.width < recorder::MIN_SIZE || rect.height < recorder::MIN_SIZE {
        return Err("That area is too small. Drag a bigger box".to_string());
    }
    let file = new_recording_file(Path::new(&settings.captures_dir))?;
    let options = recorder::Options { sound: settings.record_sound, mic: settings.record_mic };
    let recording = recorder::Session::begin(options);
    {
        let (app, rect) = (app.clone(), rect.clone());
        window_thread::run(move || {
            if let Err(e) = toast::show_record_bar(&app, &rect) {
                eprintln!("[snapclip] {}", e);
                recorder::bar_action("discard");
            }
        });
    }
    let outcome = recording.record(rect, settings.record_fps as u32, &file);
    {
        let app = app.clone();
        window_thread::run(move || {
            window_thread::pause(15);
            toast::hide_record_bar(&app);
        });
    }
    let done = match outcome {
        Ok(Some(done)) => done,
        other => {
            let _ = fs::remove_file(&file);
            return other.map(|_| ());
        }
    };
    drop(session);

    let mut settings = current_settings(app)?;
    if (settings.record_sound, settings.record_mic) != (done.sound, done.mic) {
        settings.record_sound = done.sound;
        settings.record_mic = done.mic;
        settings = persist_settings(app, &app.state::<SnapClipState>(), settings)?;
    }
    let item = move_recording_to_history(
        Path::new(&settings.captures_dir),
        &file,
        (done.width, done.height),
        settings.retention_cap,
        None,
    )?;
    drop(recording);
    show_file_result(app, &settings, item, video_poster)?;
    if let Some(why) = done.ended_because {
        show_notice(app, "The recording ended", Some(format!("{}. Your video is saved", why)));
    }
    Ok(())
}
