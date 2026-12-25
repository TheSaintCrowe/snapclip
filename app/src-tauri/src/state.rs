use crate::files::read_json_or_keep_broken;
use crate::hotkeys::Tool;
use crate::paths::{app_config_dir, default_captures_dir, strip_win_extended_prefix};
use crate::pin::PinnedCapturePayload;
use crate::settings::AppSettings;
use crate::toast::{MicroToastPayload, ToastCapturePayload};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PendingMainIntent {
    pub open_capture: Option<ToastCapturePayload>,
    pub open_view: Option<String>,
}

impl PendingMainIntent {
    pub fn capture(payload: ToastCapturePayload) -> Self {
        Self { open_capture: Some(payload), open_view: None }
    }

    pub fn view(name: &str) -> Self {
        Self { open_capture: None, open_view: Some(name.to_string()) }
    }
}

pub struct SnapClipState {
    pub settings: Mutex<AppSettings>,
    pub pending_toast: Mutex<Option<ToastCapturePayload>>,
    pub pending_micro_toast: Mutex<Option<MicroToastPayload>>,
    pub pending_main_intent: Mutex<Option<PendingMainIntent>>,
    pub pinned_items: Mutex<HashMap<String, PinnedCapturePayload>>,
    pub active_hotkeys: Mutex<Vec<(u32, Tool)>>,
    pub refused_hotkeys: Mutex<Vec<Tool>>,
}

impl SnapClipState {
    pub fn load() -> Self {
        let cfg_path = app_config_dir().join("settings.json");
        let default_dir = default_captures_dir();
        let mut settings = read_json_or_keep_broken::<AppSettings>(&cfg_path)
            .unwrap_or_else(|| AppSettings::default_for_dir(&default_dir));
        settings.captures_dir =
            strip_win_extended_prefix(Path::new(&settings.captures_dir)).to_string_lossy().to_string();
        let _ = fs::create_dir_all(&settings.captures_dir);
        Self {
            settings: Mutex::new(settings),
            pending_toast: Mutex::new(None),
            pending_micro_toast: Mutex::new(None),
            pending_main_intent: Mutex::new(None),
            pinned_items: Mutex::new(HashMap::new()),
            active_hotkeys: Mutex::new(Vec::new()),
            refused_hotkeys: Mutex::new(Vec::new()),
        }
    }

    pub fn settings(&self) -> Result<AppSettings, String> {
        self.settings.lock().map(|s| s.clone()).map_err(|_| "Settings lock poisoned".to_string())
    }

    pub fn captures_dir(&self) -> Result<String, String> {
        Ok(self.settings()?.captures_dir)
    }
}

pub fn current_settings(app: &AppHandle) -> Result<AppSettings, String> {
    app.state::<SnapClipState>().settings()
}
