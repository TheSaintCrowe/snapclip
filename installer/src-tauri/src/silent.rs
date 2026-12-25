use crate::installer::{perform_install, InstallOptions, MANIFEST_FILENAME};
use std::io::Write;
use std::path::Path;

const MARK: &str = "StudioSetup:silent-1";

fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

pub fn run_if_asked() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a.eq_ignore_ascii_case(name));
    if !has("--silent") {
        return None;
    }
    say(MARK);
    let dir = args.iter().position(|a| a == "--dir").and_then(|i| args.get(i + 1)).cloned();
    match install(dir, has("--relaunch")) {
        Ok(()) => Some(0),
        Err(e) if e == "APP_OPEN" => {
            say("error it is still open");
            Some(1)
        }
        Err(e) => {
            say(&format!("error {}", e.replace(['\r', '\n'], " ")));
            Some(1)
        }
    }
}

fn install(dir: Option<String>, relaunch: bool) -> Result<(), String> {
    let config = crate::get_installer_config();
    let fresh = match (config.mode.as_str(), &dir) {
        ("uninstall", _) => return Err("this is the uninstaller".into()),
        ("downgrade", None) => return Err("a newer version is installed".into()),
        (mode, None) => mode == "install",
        (_, Some(_)) => false,
    };
    let dir = dir.unwrap_or(config.default_install_dir);

    let old: serde_json::Value = std::fs::read(Path::new(&dir).join(MANIFEST_FILENAME))
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default();
    let desktop = dirs::desktop_dir().unwrap_or_default();
    let shortcuts: Vec<bool> = old["shortcuts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
        .filter(|s| Path::new(s).is_file())
        .map(|s| Path::new(s).starts_with(&desktop))
        .collect();
    let options = InstallOptions {
        install_dir: dir,
        desktop_shortcut: fresh || shortcuts.contains(&true),
        start_menu_shortcut: fresh || shortcuts.contains(&false),
    };
    let done = perform_install(&options, |step, percent| say(&format!("progress {percent} {step}")))?;
    if relaunch {
        std::process::Command::new(&done.exe_path)
            .spawn()
            .map_err(|e| format!("it could not be started ({e})"))?;
    }
    Ok(())
}
