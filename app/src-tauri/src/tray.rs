use crate::hotkeys::Tool;
use crate::main_window;
use crate::settings::AppSettings;
use crate::state::PendingMainIntent;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

const TRAY_ID: &str = "main-tray";

pub fn remove(app: &AppHandle) {
    let _ = app.remove_tray_by_id(TRAY_ID);
}

pub fn ensure(app: &AppHandle, settings: &AppSettings) {
    if !settings.show_tray_icon {
        remove(app);
        return;
    }
    if app.tray_by_id(TRAY_ID).is_some() {
        return;
    }
    if let Err(e) = build(app, settings) {
        eprintln!("[snapclip] tray icon failed: {}", e);
    }
}

fn build(app: &AppHandle, settings: &AppSettings) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let tool = |t: Tool| item(t.id(), &format!("{} ({})", t.label(), t.combo(&settings.hotkeys)));
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Open SnapClip")?,
            &item("settings", "Settings")?,
            &PredefinedMenuItem::separator(app)?,
            &tool(Tool::Region)?,
            &tool(Tool::Window)?,
            &tool(Tool::Monitor)?,
            &PredefinedMenuItem::separator(app)?,
            &tool(Tool::Record)?,
            &tool(Tool::Scroll)?,
            &tool(Tool::Ocr)?,
            &tool(Tool::Color)?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", "Quit SnapClip")?,
        ],
    )?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("SnapClip")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                main_window::show_soon(tray.app_handle(), true);
            }
        })
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "open" => main_window::show_soon(app, true),
            "settings" => main_window::open_with(app, PendingMainIntent::view("settings")),
            "quit" => crate::quit(app),
            id => {
                if let Some(tool) = Tool::from_id(id) {
                    crate::run_tool(app, tool);
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
