use crate::state::{PendingMainIntent, SnapClipState};
use crate::win_integration;
use crate::window_thread;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub fn hide_to_tray(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.destroy();
    }
    win_integration::trim_idle_working_set(app);
}

pub fn show(app: &AppHandle, focus: bool) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_skip_taskbar(false);
        let _ = win.unminimize();
        let _ = win.show();
        if focus {
            bring_to_front(&win);
        }
        return;
    }

    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("SnapClip")
        .inner_size(1240.0, 780.0)
        .min_inner_size(960.0, 620.0)
        .decorations(false)
        .resizable(true)
        .center()
        .background_color(tauri::window::Color(0x0B, 0x0B, 0x0D, 0xFF))
        .visible(true);

    if let Ok(win) = builder.build() {
        let _ = win.set_skip_taskbar(false);
        if focus {
            bring_to_front(&win);
        }
    }
}

pub fn open_with(app: &AppHandle, intent: PendingMainIntent) {
    let app = app.clone();
    window_thread::run(move || {
        if let Ok(mut guard) = app.state::<SnapClipState>().pending_main_intent.lock() {
            *guard = Some(intent);
        }
        show(&app, true);
        let _ = app.emit_to("main", "snapclip:main-intent", ());
    });
}

pub fn show_soon(app: &AppHandle, focus: bool) {
    let app = app.clone();
    window_thread::run(move || show(&app, focus));
}

fn bring_to_front(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_SHOW};
        unsafe {
            ShowWindow(hwnd.0 as _, SW_SHOW);
            SetForegroundWindow(hwnd.0 as _);
        }
    }
    let _ = win.set_focus();
}
