use crate::settings::HotkeySettings;
use crate::state::SnapClipState;
use std::str::FromStr;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Region,
    Window,
    Monitor,
    Record,
    Scroll,
    Ocr,
    Color,
}

impl Tool {
    pub const ALL: [Tool; 7] =
        [Tool::Region, Tool::Window, Tool::Monitor, Tool::Record, Tool::Scroll, Tool::Ocr, Tool::Color];

    pub fn id(self) -> &'static str {
        match self {
            Tool::Region => "region",
            Tool::Window => "window",
            Tool::Monitor => "monitor",
            Tool::Record => "record",
            Tool::Scroll => "scrollCapture",
            Tool::Ocr => "ocr",
            Tool::Color => "eyedropper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Region => "Region Snip",
            Tool::Window => "Window Snip",
            Tool::Monitor => "Full Screen",
            Tool::Record => "Record Video",
            Tool::Scroll => "Scroll Capture",
            Tool::Ocr => "Copy Text (OCR)",
            Tool::Color => "Pick Color",
        }
    }

    pub fn from_id(id: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.id() == id)
    }

    pub fn combo(self, keys: &HotkeySettings) -> &str {
        match self {
            Tool::Region => &keys.region,
            Tool::Window => &keys.window,
            Tool::Monitor => &keys.monitor,
            Tool::Record => &keys.record,
            Tool::Scroll => &keys.scroll_capture,
            Tool::Ocr => &keys.ocr,
            Tool::Color => &keys.eyedropper,
        }
    }
}

fn works_without_modifier(key: Code) -> bool {
    use Code::*;
    matches!(
        key,
        PrintScreen
            | F1
            | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
    )
}

pub fn parse_combo(combo: &str) -> Result<Shortcut, String> {
    let known_names = combo
        .split('+')
        .map(|part| match part.trim() {
            p if p.eq_ignore_ascii_case("win") || p.eq_ignore_ascii_case("meta") => "Super",
            p => p,
        })
        .collect::<Vec<_>>()
        .join("+");
    let shortcut =
        Shortcut::from_str(&known_names).map_err(|_| format!("\"{}\" can't be used as a shortcut", combo))?;

    let held = shortcut.mods - Modifiers::SHIFT;
    let too_simple = held.is_empty() || shortcut.mods == Modifiers::CONTROL;
    if too_simple && !works_without_modifier(shortcut.key) {
        return Err(format!(
            "{} would get in the way of other programs. Use two of Ctrl, Shift, Alt and Win, like Ctrl+Shift+S",
            combo
        ));
    }
    Ok(shortcut)
}

pub fn parse_all(keys: &HotkeySettings) -> Result<Vec<(Tool, Shortcut)>, String> {
    let mut out: Vec<(Tool, Shortcut)> = Vec::new();
    for tool in Tool::ALL {
        let shortcut = parse_combo(tool.combo(keys))?;
        if let Some((other, _)) = out.iter().find(|(_, s)| s.id() == shortcut.id()) {
            return Err(format!("{} is already used for {}", tool.combo(keys), other.label()));
        }
        out.push((tool, shortcut));
    }
    Ok(out)
}

pub fn register(app: &AppHandle, keys: &HotkeySettings) -> Vec<Tool> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut active = Vec::new();
    let mut refused = Vec::new();
    for tool in Tool::ALL {
        let Ok(shortcut) = parse_combo(tool.combo(keys)) else {
            refused.push(tool);
            continue;
        };
        if gs.register(shortcut).is_ok() {
            active.push((shortcut.id(), tool));
        } else {
            refused.push(tool);
        }
    }
    let state = app.state::<SnapClipState>();
    if let Ok(mut guard) = state.active_hotkeys.lock() {
        *guard = active;
    }
    if let Ok(mut guard) = state.refused_hotkeys.lock() {
        *guard = refused.clone();
    }
    refused
}

pub fn tool_for(app: &AppHandle, shortcut: &Shortcut) -> Option<Tool> {
    let state = app.state::<SnapClipState>();
    let guard = state.active_hotkeys.lock().ok()?;
    guard.iter().find(|(id, _)| *id == shortcut.id()).map(|(_, tool)| *tool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_are_all_usable() {
        assert_eq!(parse_all(&HotkeySettings::default()).unwrap().len(), 7);
    }

    #[test]
    fn everything_the_settings_page_can_record_is_understood() {
        for combo in [
            "Win+Ctrl+Alt+Shift+K",
            "Win+Shift+X",
            "Ctrl+Alt+1",
            "Ctrl+Shift+ArrowUp",
            "Alt+Shift+[",
            "Ctrl+Shift+Numpad4",
            "Ctrl+Alt+Space",
            "Ctrl+Shift+-",
            "PrintScreen",
            "Shift+PrintScreen",
            "F9",
        ] {
            assert!(parse_combo(combo).is_ok(), "{}", combo);
        }
        for key in [
            "Enter",
            "Tab",
            "Backspace",
            "Delete",
            "Insert",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Pause",
            "ScrollLock",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
            "NumpadAdd",
            "NumpadSubtract",
            "NumpadMultiply",
            "NumpadDivide",
            "NumpadDecimal",
            "NumpadEnter",
            "=",
            "]",
            "\\",
            ";",
            "'",
            ",",
            ".",
            "/",
            "`",
            "0",
            "9",
            "Z",
            "F24",
        ] {
            assert!(parse_combo(&format!("Ctrl+Alt+{}", key)).is_ok(), "{}", key);
        }
        let s = parse_combo("Win+Shift+X").unwrap();
        assert!(s.matches(Modifiers::SUPER | Modifiers::SHIFT, Code::KeyX));
    }

    #[test]
    fn shortcuts_that_would_break_other_programs_are_refused() {
        for combo in ["S", "Shift+S", "Ctrl+C", "Ctrl+V", "", "Ctrl+Shift", "Ctrl+Shift+Nope"] {
            assert!(parse_combo(combo).is_err(), "{}", combo);
        }
    }

    #[test]
    fn same_shortcut_twice_is_refused_even_when_written_differently() {
        let keys = HotkeySettings { window: "Shift+Ctrl+S".to_string(), ..HotkeySettings::default() };
        assert!(parse_all(&keys).unwrap_err().contains("Region Snip"));
    }

    #[test]
    fn tool_ids_round_trip() {
        for tool in Tool::ALL {
            assert_eq!(Tool::from_id(tool.id()), Some(tool));
        }
        assert_eq!(Tool::from_id("quit"), None);
    }
}
