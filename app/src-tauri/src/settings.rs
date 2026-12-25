use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeySettings {
    #[serde(default = "default_region_hotkey")]
    pub region: String,
    #[serde(default = "default_window_hotkey")]
    pub window: String,
    #[serde(default = "default_monitor_hotkey")]
    pub monitor: String,
    #[serde(default = "default_record_hotkey", alias = "gif")]
    pub record: String,
    #[serde(default = "default_scroll_hotkey")]
    pub scroll_capture: String,
    #[serde(default = "default_ocr_hotkey")]
    pub ocr: String,
    #[serde(default = "default_eyedropper_hotkey")]
    pub eyedropper: String,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            region: default_region_hotkey(),
            window: default_window_hotkey(),
            monitor: default_monitor_hotkey(),
            record: default_record_hotkey(),
            scroll_capture: default_scroll_hotkey(),
            ocr: default_ocr_hotkey(),
            eyedropper: default_eyedropper_hotkey(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub captures_dir: String,
    pub auto_copy_on_capture: bool,
    pub retention_cap: Option<usize>,
    pub default_delay_secs: u8,
    pub discord_gif_target: bool,
    pub default_gif_fps: u16,
    #[serde(default = "default_record_fps")]
    pub record_fps: u16,
    #[serde(default = "yes")]
    pub record_sound: bool,
    #[serde(default)]
    pub record_mic: bool,
    #[serde(default = "default_blur_strength_val")]
    pub default_blur_strength: u32,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub replace_snipping_tool: bool,
    #[serde(default)]
    pub hotkeys: HotkeySettings,
    #[serde(default = "default_start_minimized_to_tray")]
    pub start_minimized_to_tray: bool,
    #[serde(default = "default_after_capture_action")]
    pub after_capture_action: String,
    #[serde(default)]
    pub show_tray_icon: bool,
}

impl AppSettings {
    pub fn default_for_dir(dir: &Path) -> Self {
        Self {
            captures_dir: dir.to_string_lossy().to_string(),
            auto_copy_on_capture: true,
            retention_cap: Some(100),
            default_delay_secs: 0,
            discord_gif_target: true,
            default_gif_fps: 15,
            record_fps: default_record_fps(),
            record_sound: true,
            record_mic: false,
            default_blur_strength: default_blur_strength_val(),
            start_with_windows: false,
            replace_snipping_tool: false,
            hotkeys: HotkeySettings::default(),
            start_minimized_to_tray: default_start_minimized_to_tray(),
            after_capture_action: default_after_capture_action(),
            show_tray_icon: false,
        }
    }
}

fn default_region_hotkey() -> String {
    "Ctrl+Shift+S".to_string()
}

fn default_window_hotkey() -> String {
    "Ctrl+Shift+W".to_string()
}

fn default_monitor_hotkey() -> String {
    "Ctrl+Shift+F".to_string()
}

fn default_record_hotkey() -> String {
    "Ctrl+Shift+G".to_string()
}

fn default_scroll_hotkey() -> String {
    "Ctrl+Shift+L".to_string()
}

fn default_ocr_hotkey() -> String {
    "Ctrl+Shift+O".to_string()
}

fn default_eyedropper_hotkey() -> String {
    "Ctrl+Shift+C".to_string()
}

fn yes() -> bool {
    true
}

fn default_record_fps() -> u16 {
    60
}

fn default_blur_strength_val() -> u32 {
    24
}

fn default_start_minimized_to_tray() -> bool {
    true
}

fn default_after_capture_action() -> String {
    "popup".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::write_json_atomic;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn settings_atomic_persistence_and_v10_migration() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("settings.json");

        let legacy_json = r#"{
            "capturesDir": "/tmp/caps",
            "autoCopyOnCapture": false,
            "retentionCap": 50,
            "defaultDelaySecs": 3,
            "discordGifTarget": true,
            "defaultGifFps": 20
        }"#;
        let migrated: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(migrated.default_blur_strength, 24);
        assert!(!migrated.start_with_windows);
        assert!(!migrated.replace_snipping_tool);
        assert_eq!(migrated.hotkeys.region, "Ctrl+Shift+S");

        let mut s = AppSettings::default_for_dir(dir.path());
        s.default_blur_strength = 36;
        s.replace_snipping_tool = true;
        s.start_with_windows = true;
        s.hotkeys.region = "Alt+Shift+S".to_string();
        write_json_atomic(&cfg_path, &s).unwrap();

        let loaded: AppSettings = serde_json::from_slice(&fs::read(&cfg_path).unwrap()).unwrap();
        assert_eq!(loaded, s);
    }

    #[test]
    fn settings_v11_to_v12_migration_defaults_tray_and_popup() {
        let v11_json = r#"{
            "capturesDir": "/tmp/caps",
            "autoCopyOnCapture": true,
            "retentionCap": 100,
            "defaultDelaySecs": 0,
            "discordGifTarget": true,
            "defaultGifFps": 15,
            "defaultBlurStrength": 24,
            "startWithWindows": true,
            "replaceSnippingTool": true,
            "hotkeys": {
                "region": "Ctrl+Shift+S",
                "window": "Ctrl+Shift+W",
                "monitor": "Ctrl+Shift+F",
                "gif": "Ctrl+Shift+G"
            }
        }"#;
        let migrated: AppSettings = serde_json::from_str(v11_json).unwrap();
        assert!(migrated.start_minimized_to_tray);
        assert_eq!(migrated.after_capture_action, "popup");
        assert!(migrated.start_with_windows);
        assert!(migrated.replace_snipping_tool);
    }

    #[test]
    fn settings_v12_to_v13_migration_defaults_no_tray_and_power_hotkeys() {
        let dir = tempdir().unwrap();
        let defaults = AppSettings::default_for_dir(dir.path());
        assert!(!defaults.show_tray_icon);
        assert_eq!(defaults.hotkeys.scroll_capture, "Ctrl+Shift+L");
        assert_eq!(defaults.hotkeys.ocr, "Ctrl+Shift+O");
        assert_eq!(defaults.hotkeys.eyedropper, "Ctrl+Shift+C");

        let v12_json = r#"{
            "capturesDir": "/tmp/caps",
            "autoCopyOnCapture": true,
            "retentionCap": 100,
            "defaultDelaySecs": 0,
            "discordGifTarget": true,
            "defaultGifFps": 15,
            "defaultBlurStrength": 24,
            "startWithWindows": true,
            "replaceSnippingTool": true,
            "startMinimizedToTray": true,
            "afterCaptureAction": "popup",
            "hotkeys": {
                "region": "Ctrl+Shift+S",
                "window": "Ctrl+Shift+W",
                "monitor": "Ctrl+Shift+F",
                "gif": "Ctrl+Shift+G"
            }
        }"#;
        let migrated: AppSettings = serde_json::from_str(v12_json).unwrap();
        assert!(!migrated.show_tray_icon);
        assert_eq!(migrated.hotkeys.scroll_capture, "Ctrl+Shift+L");
        assert_eq!(migrated.hotkeys.ocr, "Ctrl+Shift+O");
        assert_eq!(migrated.hotkeys.eyedropper, "Ctrl+Shift+C");
        assert!(migrated.start_minimized_to_tray);
    }
}
