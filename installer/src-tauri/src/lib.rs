pub mod installer;
pub mod silent;
pub mod smart_update;

use installer::{
    default_install_dir, detect_uninstall_dir, perform_install, uninstall_from_manifest, InstallOptions,
    InstallProgress, InstallResult, UninstallResult, APP_EXE_NAME, APP_VERSION, MANIFEST_FILENAME,
    UNINSTALL_REG_SUBKEY,
};
use serde::Serialize;
use smart_update::{detect_existing_install, determine_install_mode};
use std::path::Path;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerConfig {
    pub version: String,
    pub mode: String,
    pub installed_version: Option<String>,
    pub default_install_dir: String,
    pub existing_install_dir: Option<String>,
    pub uninstall_dir: String,
}

#[tauri::command]
fn get_installer_config() -> InstallerConfig {
    let is_uninstall = std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall"));
    let default_dir = default_install_dir();
    if is_uninstall {
        return InstallerConfig {
            version: APP_VERSION.to_string(),
            mode: "uninstall".to_string(),
            installed_version: None,
            default_install_dir: default_dir,
            existing_install_dir: None,
            uninstall_dir: detect_uninstall_dir(),
        };
    }

    let existing = detect_existing_install(
        UNINSTALL_REG_SUBKEY,
        Path::new(&default_dir),
        APP_EXE_NAME,
        MANIFEST_FILENAME,
    );
    let mode = determine_install_mode(existing.as_ref().map(|e| e.installed_version.as_str()), APP_VERSION);

    InstallerConfig {
        version: APP_VERSION.to_string(),
        mode: mode.as_str().to_string(),
        installed_version: existing.as_ref().map(|e| e.installed_version.clone()),
        default_install_dir: existing.as_ref().map(|e| e.install_dir.clone()).unwrap_or(default_dir),
        existing_install_dir: existing.map(|e| e.install_dir),
        uninstall_dir: detect_uninstall_dir(),
    }
}

fn report_progress(app: &AppHandle, step: &str, percent: u8) {
    let _ = app.emit("install-progress", InstallProgress { step: step.to_string(), percent });
}

#[tauri::command]
async fn run_install(app: AppHandle, options: InstallOptions) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        perform_install(&options, |step, percent| report_progress(&app, step, percent))
    })
    .await
    .map_err(|e| format!("Setup stopped unexpectedly: {}", e))?
}

#[tauri::command]
async fn run_uninstall(app: AppHandle, install_dir: String) -> Result<UninstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        uninstall_from_manifest(Path::new(&install_dir), |step, percent| report_progress(&app, step, percent))
    })
    .await
    .map_err(|e| format!("Uninstall stopped unexpectedly: {}", e))?
}

#[tauri::command]
fn launch_installed_app(exe_path: String) -> Result<(), String> {
    let path = Path::new(&exe_path);
    let meta =
        std::fs::symlink_metadata(path).map_err(|_| "Installed executable was not found".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Refusing to launch non-regular executable".to_string());
    }
    let name_ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case(APP_EXE_NAME))
        .unwrap_or(false);
    if !name_ok {
        return Err("Launch target must be snapclip.exe".to_string());
    }
    std::process::Command::new(path).spawn().map_err(|e| format!("Failed to launch SnapClip: {}", e))?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Some(code) = silent::run_if_asked() {
        std::process::exit(code);
    }
    if installer::relaunch_uninstaller_from_temp() {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_installer_config,
            run_install,
            run_uninstall,
            launch_installed_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SnapClip Setup");
}
