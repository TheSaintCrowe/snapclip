use crate::smart_update::{
    is_app_open, is_forbidden_system_dir, prune_obsolete_tracked_files, strip_verbatim_prefix,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

pub const APP_NAME: &str = "SnapClip";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MANIFEST_FILENAME: &str = "install-manifest.json";
pub const APP_EXE_NAME: &str = "snapclip.exe";
pub const UNINSTALLER_FILENAME: &str = "Uninstall-SnapClip.exe";
pub const UNINSTALL_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SnapClip";

pub const LEGACY_MALFORMED_UNINSTALL_REG_SUBKEY: &str =
    "SoftwareMicrosoftWindowsCurrentVersionUninstallSnapClip";

pub const APP_OPEN_ERROR: &str = "APP_OPEN";

const MAX_ZIP_ENTRIES: usize = 512;
const MAX_TOTAL_EXTRACTED_BYTES: u64 = 256 * 1024 * 1024;
const S_IFMT: u32 = 0o170000;
const S_IFLNK: u32 = 0o120000;

include!(concat!(env!("OUT_DIR"), "/payload_meta.rs"));

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOptions {
    pub install_dir: String,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub step: String,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub install_dir: String,
    pub exe_path: String,
    pub shortcuts_created: Vec<String>,
    pub manifest_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub install_dir: String,
    pub files_removed: usize,
    pub shortcuts_removed: usize,
    pub dirs_removed: usize,
    pub registry_removed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallManifest {
    pub version: String,
    pub install_dir: String,
    pub files: Vec<String>,
    pub created_dirs: Vec<String>,
    pub shortcuts: Vec<String>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn verify_payload_sha256(bytes: &[u8], expected_hex: &str) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("Embedded installer payload is empty".to_string());
    }
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err(format!("Payload SHA-256 mismatch (expected {}, got {})", expected_hex, actual));
    }
    Ok(actual)
}

pub fn default_install_dir() -> String {
    let base = dirs::data_local_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    base.join("Programs").join(APP_NAME).to_string_lossy().to_string()
}

fn dir_argument() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip_while(|a| a != "--dir");
    args.next()?;
    args.next().map(PathBuf::from)
}

pub fn relaunch_uninstaller_from_temp() -> bool {
    let wants_uninstall = std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall"));
    if !wants_uninstall || dir_argument().is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent().filter(|d| d.join(MANIFEST_FILENAME).is_file()) else {
        return false;
    };
    let copy = std::env::temp_dir().join(format!("SnapClip-Uninstall-{}.exe", std::process::id()));
    fs::copy(&exe, &copy).is_ok()
        && std::process::Command::new(&copy)
            .arg("--uninstall")
            .arg("--dir")
            .arg(dir)
            .current_dir(std::env::temp_dir())
            .spawn()
            .is_ok()
}

pub fn detect_uninstall_dir() -> String {
    if let Some(dir) = dir_argument().filter(|d| d.join(MANIFEST_FILENAME).is_file()) {
        return dir.to_string_lossy().to_string();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.join(MANIFEST_FILENAME).is_file() {
                return parent.to_string_lossy().to_string();
            }
        }
    }
    default_install_dir()
}

pub fn validate_install_dir(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Install directory cannot be empty".to_string());
    }
    let raw_str = path.to_string_lossy();
    if raw_str.split(&['/', '\\'][..]).any(|seg| seg == "..") {
        return Err("Install directory cannot contain '..' traversal".to_string());
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Install directory cannot contain '..' traversal".to_string());
        }
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("Install directory cannot be a symbolic link".to_string());
        }
    }
    let mut depth = 0usize;
    for comp in path.components() {
        if matches!(comp, Component::Normal(_)) {
            depth += 1;
        }
    }
    if depth == 0 {
        return Err("Refusing to install directly into filesystem root".to_string());
    }
    Ok(path.to_path_buf())
}

pub fn normalize_install_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Install directory cannot be empty".to_string());
    }
    let picked = PathBuf::from(trimmed);
    if !picked.is_absolute() {
        return Err("Please choose a full folder path, like C:\\Apps".to_string());
    }
    let is_own_folder =
        picked.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(APP_NAME)).unwrap_or(false);
    let dir = if is_own_folder || picked.join(MANIFEST_FILENAME).is_file() {
        picked
    } else {
        picked.join(APP_NAME)
    };
    let dir = validate_install_dir(&dir)?;
    if is_forbidden_system_dir(&dir) {
        return Err("SnapClip cannot be installed inside a Windows system folder".to_string());
    }
    let has_other_files = fs::read_dir(&dir).map(|mut entries| entries.next().is_some()).unwrap_or(false)
        && !dir.join(MANIFEST_FILENAME).is_file()
        && !dir.join(APP_EXE_NAME).is_file();
    if has_other_files {
        return Err(format!(
            "'{}' already contains other files. Please choose a different folder.",
            dir.display()
        ));
    }
    Ok(dir)
}

fn read_manifest(dir: &Path) -> Option<InstallManifest> {
    let bytes = fs::read(dir.join(MANIFEST_FILENAME)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn sanitize_zip_entry_path(raw: &str) -> Result<PathBuf, String> {
    if raw.contains('\0') {
        return Err("Archive entry contains NUL byte".to_string());
    }
    let normalized = raw.replace('\\', "/");
    let p = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Unsafe archive entry path rejected: {}", raw));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!("Empty archive entry path: {}", raw));
    }
    Ok(clean)
}

pub fn extract_payload_zip(zip_bytes: &[u8], dest_dir: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let valid_dest = validate_install_dir(dest_dir)?;
    fs::create_dir_all(&valid_dest).map_err(|e| format!("Failed to create install directory: {}", e))?;
    let canon_dest =
        fs::canonicalize(&valid_dest).map_err(|e| format!("Failed to resolve install directory: {}", e))?;

    let reader = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("Invalid payload archive: {}", e))?;

    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!("Archive exceeds {} entry limit", MAX_ZIP_ENTRIES));
    }

    let mut extracted_files = Vec::new();
    let mut created_dirs = BTreeSet::new();
    let mut total_bytes: u64 = 0;

    for i in 0..archive.len() {
        let mut entry =
            archive.by_index(i).map_err(|e| format!("Failed to read archive entry {}: {}", i, e))?;

        if entry.is_symlink() {
            return Err(format!("Refusing symlink entry in archive: {}", entry.name()));
        }
        if let Some(mode) = entry.unix_mode() {
            if (mode & S_IFMT) == S_IFLNK {
                return Err(format!("Refusing symlink entry in archive: {}", entry.name()));
            }
        }

        let rel = sanitize_zip_entry_path(entry.name())?;
        let out_path = canon_dest.join(&rel);
        if !out_path.starts_with(&canon_dest) {
            return Err(format!("Archive entry escapes target: {}", entry.name()));
        }

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Failed to create directory: {}", e))?;
            created_dirs.insert(rel.to_string_lossy().to_string());
            continue;
        }

        if let Some(parent) = out_path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to create parent dir: {}", e))?;
            }
            if let Ok(rel_parent) = parent.strip_prefix(&canon_dest) {
                if !rel_parent.as_os_str().is_empty() {
                    created_dirs.insert(rel_parent.to_string_lossy().to_string());
                }
            }
        }

        if let Ok(meta) = fs::symlink_metadata(&out_path) {
            if meta.file_type().is_symlink() {
                return Err(format!("Refusing to overwrite symlink: {}", out_path.display()));
            }
        }

        let mut tmp_name = out_path.clone().into_os_string();
        tmp_name.push(".new");
        let tmp_path = PathBuf::from(tmp_name);
        let mut out_file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create '{}': {}", tmp_path.display(), e))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry.read(&mut buf).map_err(|e| format!("Read error for '{}': {}", entry.name(), e))?;
            if n == 0 {
                break;
            }
            total_bytes = total_bytes.saturating_add(n as u64);
            if total_bytes > MAX_TOTAL_EXTRACTED_BYTES {
                return Err("Archive exceeds 256 MiB safety limit".to_string());
            }
            io::Write::write_all(&mut out_file, &buf[..n])
                .map_err(|e| format!("Write error for '{}': {}", out_path.display(), e))?;
        }
        drop(out_file);
        fs::rename(&tmp_path, &out_path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed to replace '{}': {}", out_path.display(), e)
        })?;

        extracted_files.push(rel.to_string_lossy().to_string());
    }

    Ok((extracted_files, created_dirs.into_iter().collect()))
}

#[cfg(windows)]
fn create_shortcuts(exe_path: &Path, desktop: bool, start_menu: bool) -> Result<Vec<String>, String> {
    let mut created = Vec::new();
    let target = exe_path.to_string_lossy().to_string();

    if desktop {
        if let Some(desktop_dir) = dirs::desktop_dir() {
            let lnk = desktop_dir.join(format!("{}.lnk", APP_NAME));
            let sl = mslnk::ShellLink::new(&target)
                .map_err(|e| format!("Failed to build desktop shortcut: {}", e))?;
            sl.create_lnk(&lnk).map_err(|e| format!("Failed to write desktop shortcut: {}", e))?;
            created.push(lnk.to_string_lossy().to_string());
        }
    }

    if start_menu {
        if let Some(roaming) = dirs::config_dir() {
            let programs = roaming.join("Microsoft").join("Windows").join("Start Menu").join("Programs");
            let _ = fs::create_dir_all(&programs);
            let lnk = programs.join(format!("{}.lnk", APP_NAME));
            let sl = mslnk::ShellLink::new(&target)
                .map_err(|e| format!("Failed to build Start Menu shortcut: {}", e))?;
            sl.create_lnk(&lnk).map_err(|e| format!("Failed to write Start Menu shortcut: {}", e))?;
            created.push(lnk.to_string_lossy().to_string());
        }
    }
    Ok(created)
}

#[cfg(not(windows))]
fn create_shortcuts(_exe_path: &Path, _desktop: bool, _start_menu: bool) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(windows)]
fn write_uninstall_registry(install_dir: &Path, uninstaller_exe: &Path) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(LEGACY_MALFORMED_UNINSTALL_REG_SUBKEY);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_REG_SUBKEY)
        .map_err(|e| format!("Failed to write HKCU Uninstall key: {}", e))?;

    let _ = key.set_value("DisplayName", &APP_NAME);
    let _ = key.set_value("DisplayVersion", &APP_VERSION);
    let _ = key.set_value("Publisher", &"TheSaintCrowe");
    let _ = key.set_value("DisplayIcon", &install_dir.join(APP_EXE_NAME).to_string_lossy().to_string());
    let _ = key.set_value("InstallLocation", &install_dir.to_string_lossy().to_string());
    let _ = key.set_value("UninstallString", &format!("\"{}\" --uninstall", uninstaller_exe.display()));
    let _ = key.set_value("NoModify", &1u32);
    let _ = key.set_value("NoRepair", &1u32);
    Ok(())
}

#[cfg(not(windows))]
fn write_uninstall_registry(_install_dir: &Path, _uninstaller_exe: &Path) -> Result<(), String> {
    Ok(())
}

pub fn remove_disabled_hotkey_char(existing: &str, ch: char) -> String {
    let upper = ch.to_ascii_uppercase();
    existing.chars().filter(|c| c.to_ascii_uppercase() != upper).collect()
}

#[cfg(windows)]
fn remove_uninstall_registry(canon_dir: &Path) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(location) =
        hkcu.open_subkey(UNINSTALL_REG_SUBKEY).and_then(|key| key.get_value::<String, _>("InstallLocation"))
    else {
        return false;
    };
    let same_dir = strip_verbatim_prefix(canon_dir)
        .to_string_lossy()
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(location.trim().trim_end_matches('\\'));
    if !same_dir {
        return false;
    }
    if let Ok(run_key) =
        hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_WRITE)
    {
        let _ = run_key.delete_value("SnapClip");
    }
    if let Ok(adv_key) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        KEY_READ | KEY_WRITE,
    ) {
        if let Ok(existing) = adv_key.get_value::<String, _>("DisabledHotkeys") {
            let cleaned = remove_disabled_hotkey_char(&existing, 'S');
            if cleaned != existing {
                if cleaned.is_empty() {
                    let _ = adv_key.delete_value("DisabledHotkeys");
                } else {
                    let _ = adv_key.set_value("DisabledHotkeys", &cleaned);
                }
            }
        }
    }
    hkcu.delete_subkey_all(UNINSTALL_REG_SUBKEY).is_ok()
}

#[cfg(not(windows))]
fn remove_uninstall_registry(_canon_dir: &Path) -> bool {
    true
}

pub fn perform_install<F: Fn(&str, u8)>(
    options: &InstallOptions,
    progress: F,
) -> Result<InstallResult, String> {
    progress("Verifying payload integrity (SHA-256)...", 12);
    verify_payload_sha256(EMBEDDED_PAYLOAD, EXPECTED_PAYLOAD_SHA256)?;

    let install_dir = normalize_install_dir(&options.install_dir)?;
    if is_app_open(APP_EXE_NAME, &install_dir.join(APP_EXE_NAME)) {
        return Err(APP_OPEN_ERROR.to_string());
    }
    let previous = read_manifest(&install_dir);
    progress("Extracting SnapClip binaries...", 35);
    let (mut files, mut created_dirs) = extract_payload_zip(EMBEDDED_PAYLOAD, &install_dir)?;

    let exe_path = install_dir.join(APP_EXE_NAME);
    if !exe_path.is_file() {
        return Err(format!("Payload missing required executable '{}'", APP_EXE_NAME));
    }

    progress("Writing README and uninstaller...", 62);
    let readme_path = install_dir.join("README.txt");
    if !readme_path.exists() {
        let _ = fs::write(
            &readme_path,
            format!(
                "SnapClip v{} - Screenshots, annotation, scrolling capture and text copy for Windows\r\n\
                 Works 100% offline. Runs invisibly in the background (optional tray icon in Settings).\r\n",
                APP_VERSION
            ),
        );
        files.push("README.txt".to_string());
    }

    let uninstaller_dest = install_dir.join(UNINSTALLER_FILENAME);
    let curr_exe =
        std::env::current_exe().map_err(|e| format!("Could not find the setup program itself: {}", e))?;
    if curr_exe != uninstaller_dest {
        fs::copy(&curr_exe, &uninstaller_dest)
            .map_err(|e| format!("Failed to write the uninstaller: {}", e))?;
    }
    files.push(UNINSTALLER_FILENAME.to_string());

    progress("Creating shortcuts...", 80);
    let shortcuts = create_shortcuts(&exe_path, options.desktop_shortcut, options.start_menu_shortcut)?;

    let mut tracked_shortcuts = shortcuts.clone();
    if let Some(old) = previous {
        if let Ok(canon) = fs::canonicalize(&install_dir) {
            prune_obsolete_tracked_files(&strip_verbatim_prefix(&canon), &old.files, &files);
        }
        for sc in old.shortcuts {
            if !tracked_shortcuts.contains(&sc) && Path::new(&sc).is_file() {
                tracked_shortcuts.push(sc);
            }
        }
        for dir in old.created_dirs {
            if !created_dirs.contains(&dir) {
                created_dirs.push(dir);
            }
        }
    }

    progress("Registering Add/Remove Programs entry...", 90);
    let _ = write_uninstall_registry(&install_dir, &uninstaller_dest);

    let manifest = InstallManifest {
        version: APP_VERSION.to_string(),
        install_dir: install_dir.to_string_lossy().to_string(),
        files,
        created_dirs,
        shortcuts: tracked_shortcuts,
    };
    let manifest_path = install_dir.join(MANIFEST_FILENAME);
    let json = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| format!("Failed to serialize install manifest: {}", e))?;
    fs::write(&manifest_path, json).map_err(|e| format!("Failed to write install manifest: {}", e))?;

    progress("Installation complete", 100);
    Ok(InstallResult {
        install_dir: install_dir.to_string_lossy().to_string(),
        exe_path: exe_path.to_string_lossy().to_string(),
        shortcuts_created: shortcuts,
        manifest_path: manifest_path.to_string_lossy().to_string(),
    })
}

fn remove_file_with_retry(path: &Path) -> io::Result<()> {
    let mut last = fs::remove_file(path);
    for _ in 0..10 {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        last = fs::remove_file(path);
    }
    last
}

pub fn uninstall_from_manifest<F: Fn(&str, u8)>(
    install_dir: &Path,
    progress: F,
) -> Result<UninstallResult, String> {
    let valid_dir = validate_install_dir(install_dir)?;
    let canon_dir =
        fs::canonicalize(&valid_dir).map_err(|e| format!("Install directory not found: {}", e))?;

    let manifest_path = canon_dir.join(MANIFEST_FILENAME);
    let manifest_bytes = fs::read(&manifest_path)
        .map_err(|e| format!("Missing install manifest '{}': {}", manifest_path.display(), e))?;
    let manifest: InstallManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|e| format!("Corrupt install manifest: {}", e))?;

    if is_app_open(APP_EXE_NAME, &canon_dir.join(APP_EXE_NAME)) {
        return Err(APP_OPEN_ERROR.to_string());
    }

    progress("Removing shortcuts...", 20);
    let mut shortcuts_removed = 0usize;
    for sc in &manifest.shortcuts {
        let p = Path::new(sc);
        if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("lnk")).unwrap_or(false)
            && p.is_file()
            && fs::remove_file(p).is_ok()
        {
            shortcuts_removed += 1;
        }
    }

    progress("Removing installed files...", 55);
    let mut files_removed = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for rel in &manifest.files {
        let clean_rel = sanitize_zip_entry_path(rel)?;
        let target = canon_dir.join(clean_rel);
        if target.starts_with(&canon_dir) && target.is_file() {
            match remove_file_with_retry(&target) {
                Ok(()) => files_removed += 1,
                Err(_) if rel == UNINSTALLER_FILENAME => {}
                Err(e) => failed.push(format!("{} ({})", rel, e)),
            }
        }
    }
    if !failed.is_empty() {
        return Err(format!("Could not remove: {}", failed.join(", ")));
    }
    if manifest_path.is_file() && fs::remove_file(&manifest_path).is_ok() {
        files_removed += 1;
    }

    progress("Cleaning empty directories...", 80);
    let mut dirs_removed = 0usize;
    let mut sorted_dirs = manifest.created_dirs.clone();
    sorted_dirs.sort_by_key(|dir| std::cmp::Reverse(dir.len()));
    for rel in sorted_dirs {
        if let Ok(clean_rel) = sanitize_zip_entry_path(&rel) {
            let d = canon_dir.join(clean_rel);
            if d.starts_with(&canon_dir) && d.is_dir() && fs::remove_dir(&d).is_ok() {
                dirs_removed += 1;
            }
        }
    }
    if fs::remove_dir(&canon_dir).is_ok() {
        dirs_removed += 1;
    }

    progress("Removing registry entry...", 95);
    let registry_removed = remove_uninstall_registry(&canon_dir) || remove_uninstall_registry(&valid_dir);
    progress("Uninstall complete", 100);

    Ok(UninstallResult {
        install_dir: canon_dir.to_string_lossy().to_string(),
        files_removed,
        shortcuts_removed,
        dirs_removed,
        registry_removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn uninstall_disabled_hotkey_cleanup_preserves_other_keys() {
        assert_eq!(super::remove_disabled_hotkey_char("LWS", 'S'), "LW");
        assert_eq!(super::remove_disabled_hotkey_char("S", 'S'), "");
        assert_eq!(super::remove_disabled_hotkey_char("ABC", 'S'), "ABC");
    }

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(data).unwrap();
            }
            zw.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn sha256_verification_passes_and_rejects_tamper() {
        let data = b"snapclip-payload";
        let expected = sha256_hex(data);
        assert!(verify_payload_sha256(data, &expected).is_ok());
        assert!(verify_payload_sha256(b"tampered", &expected).is_err());
        assert!(verify_payload_sha256(b"", &expected).is_err());
    }

    #[test]
    fn zip_slip_entries_are_rejected() {
        let malicious = build_zip(&[("../evil.exe", b"nope")]);
        let dir = tempdir().unwrap();
        let err = extract_payload_zip(&malicious, dir.path()).unwrap_err();
        assert!(err.contains("Unsafe archive entry"));
    }

    #[test]
    fn rooted_zip_entries_are_rejected() {
        let malicious = build_zip(&[("/etc/passwd", b"nope")]);
        let dir = tempdir().unwrap();
        assert!(extract_payload_zip(&malicious, dir.path()).is_err());
    }

    #[test]
    fn unix_symlink_zip_entry_is_rejected() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zw.add_symlink("link.exe", "/tmp/target", opts).unwrap();
            zw.finish().unwrap();
        }
        let dir = tempdir().unwrap();
        let err = extract_payload_zip(&cursor.into_inner(), dir.path()).unwrap_err();
        assert!(err.contains("symlink"));
    }

    #[test]
    fn valid_payload_extracts_cleanly() {
        let zip_bytes = build_zip(&[("snapclip.exe", b"MZ-snapclip-binary"), ("README.txt", b"SnapClip")]);
        let dir = tempdir().unwrap();
        let (files, _) = extract_payload_zip(&zip_bytes, dir.path()).unwrap();
        assert_eq!(files.len(), 2);
        assert!(dir.path().join("snapclip.exe").is_file());
        assert!(dir.path().join("README.txt").is_file());
    }

    #[test]
    fn manifest_uninstall_removes_only_tracked_files() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("SnapClip");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("snapclip.exe"), b"bin").unwrap();
        fs::write(target.join("README.txt"), b"readme").unwrap();
        fs::write(target.join("user-note.txt"), b"keep-me").unwrap();

        let manifest = InstallManifest {
            version: APP_VERSION.to_string(),
            install_dir: target.to_string_lossy().to_string(),
            files: vec!["snapclip.exe".to_string(), "README.txt".to_string()],
            created_dirs: vec![],
            shortcuts: vec![],
        };
        fs::write(target.join(MANIFEST_FILENAME), serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();

        let res = uninstall_from_manifest(&target, |_, _| {}).unwrap();
        assert_eq!(res.files_removed, 3);
        assert!(!target.join("snapclip.exe").exists());
        assert!(target.join("user-note.txt").exists());
    }

    #[test]
    fn install_dir_validation_blocks_traversal_and_root() {
        assert!(validate_install_dir(Path::new("")).is_err());
        assert!(validate_install_dir(Path::new("/")).is_err());
        assert!(validate_install_dir(Path::new("C:\\Apps\\..\\Evil")).is_err());
    }

    #[test]
    fn picked_folder_always_gets_its_own_snapclip_subfolder() {
        let tmp = tempdir().unwrap();
        let pick = |p: &Path| normalize_install_dir(&p.to_string_lossy());
        let own = tmp.path().join("SnapClip");

        fs::write(tmp.path().join("my-file.txt"), b"mine").unwrap();
        assert_eq!(pick(tmp.path()).unwrap(), own);
        assert_eq!(pick(&own).unwrap(), own);

        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("project.txt"), b"mine").unwrap();
        assert!(pick(&own).is_err());
        fs::write(own.join(APP_EXE_NAME), b"MZ").unwrap();
        assert_eq!(pick(&own).unwrap(), own);

        assert!(normalize_install_dir("").is_err());
        assert!(normalize_install_dir("relative").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_folder_is_refused() {
        assert!(normalize_install_dir(r"C:\Windows").is_err());
        assert!(normalize_install_dir(r"C:\Windows\System32").is_err());
    }

    #[test]
    fn updating_swaps_files_without_leftovers() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("snapclip.exe"), b"old").unwrap();
        extract_payload_zip(&build_zip(&[("snapclip.exe", b"new")]), dir.path()).unwrap();
        assert_eq!(fs::read(dir.path().join("snapclip.exe")).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn uninstall_reg_subkey_has_proper_backslashes() {
        assert_eq!(UNINSTALL_REG_SUBKEY, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SnapClip");
        assert_eq!(UNINSTALL_REG_SUBKEY.matches('\\').count(), 5);
        assert!(!UNINSTALL_REG_SUBKEY.contains('/'));
    }

    #[test]
    fn legacy_malformed_uninstall_key_is_distinct_from_correct_key() {
        assert_eq!(
            LEGACY_MALFORMED_UNINSTALL_REG_SUBKEY,
            "SoftwareMicrosoftWindowsCurrentVersionUninstallSnapClip"
        );
        assert!(!LEGACY_MALFORMED_UNINSTALL_REG_SUBKEY.contains('\\'));
        assert_ne!(LEGACY_MALFORMED_UNINSTALL_REG_SUBKEY, UNINSTALL_REG_SUBKEY);
    }
}
