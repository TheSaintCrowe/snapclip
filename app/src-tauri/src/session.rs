use crate::toast;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};

static BUSY: AtomicBool = AtomicBool::new(false);

const FADE_OUT: Duration = Duration::from_millis(300);

pub struct CaptureSession {
    app: AppHandle,
    restore_main: bool,
}

impl CaptureSession {
    pub fn begin(app: &AppHandle, hide_main: bool) -> Option<Self> {
        if BUSY.swap(true, Ordering::SeqCst) {
            return None;
        }
        let mut session = Self { app: app.clone(), restore_main: false };
        let mut wait = false;

        let has_popup = app.webview_windows().keys().any(|label| {
            toast::is_toast_family_label(label, toast::CAPTURE_TOAST_LABEL_PREFIX)
                || toast::is_toast_family_label(label, toast::MICRO_TOAST_LABEL_PREFIX)
        });
        if has_popup {
            let (tx, rx) = std::sync::mpsc::channel();
            let app_for_job = app.clone();
            crate::window_thread::run(move || {
                toast::hide_capture_toast_window(&app_for_job);
                toast::hide_micro_toast_window(&app_for_job);
                let _ = tx.send(());
            });
            let _ = rx.recv_timeout(Duration::from_secs(2));
            wait = true;
        }

        if hide_main {
            if let Some(main) = app.get_webview_window("main") {
                let on_screen = main.is_visible().unwrap_or(true) && !main.is_minimized().unwrap_or(false);
                if on_screen && main.hide().is_ok() {
                    session.restore_main = true;
                    wait = true;
                }
            }
        }
        if wait {
            std::thread::sleep(FADE_OUT);
        }
        Some(session)
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        if self.restore_main && self.app.get_webview_window("main").is_some() {
            crate::main_window::show(&self.app, true);
        }
        BUSY.store(false, Ordering::SeqCst);
    }
}
