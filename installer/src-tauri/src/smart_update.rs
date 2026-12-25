use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InstallMode {
    Install,
    Update,
    Repair,
    Downgrade,
}

impl InstallMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            InstallMode::Install => "install",
            InstallMode::Update => "update",
            InstallMode::Repair => "repair",
            InstallMode::Downgrade => "downgrade",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExistingInstall {
    pub installed_version: String,
    pub install_dir: String,
    pub source: String,
}

#[derive(Debug, Deserialize)]
struct MinimalManifest {
    version: String,
}

pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", rest))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let no_v = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')).unwrap_or(trimmed);
    let no_build = no_v.split('+').next().unwrap_or(no_v);
    let (core, is_pre) = match no_build.split_once('-') {
        Some((c, pre)) => (c, !pre.is_empty()),
        None => (no_build, false),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let major = parts[0].parse::<u64>().ok()?;
    let minor = parts[1].parse::<u64>().ok()?;
    let patch = if parts.len() == 3 { parts[2].parse::<u64>().ok()? } else { 0 };
    Some((major, minor, patch, is_pre))
}

pub fn compare_semver(a: &str, b: &str) -> Option<Ordering> {
    let (amaj, amin, apat, apre) = parse_semver(a)?;
    let (bmaj, bmin, bpat, bpre) = parse_semver(b)?;
    let ord = (amaj, amin, apat).cmp(&(bmaj, bmin, bpat));
    if ord != Ordering::Equal {
        return Some(ord);
    }
    Some(match (apre, bpre) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => Ordering::Equal,
    })
}

pub fn determine_install_mode(installed_version: Option<&str>, target_version: &str) -> InstallMode {
    let Some(installed) = installed_version else {
        return InstallMode::Install;
    };
    match compare_semver(installed, target_version) {
        Some(Ordering::Less) => InstallMode::Update,
        Some(Ordering::Equal) => InstallMode::Repair,
        Some(Ordering::Greater) => InstallMode::Downgrade,
        None => InstallMode::Repair,
    }
}

fn is_safe_version_string(v: &str) -> bool {
    let t = v.trim();
    !t.is_empty() && t.len() <= 64 && !t.chars().any(|c| c.is_control())
}

pub fn is_forbidden_system_dir(path: &Path) -> bool {
    let norm = path.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let trimmed = norm.trim_end_matches('\\');
    if trimmed.is_empty() || trimmed == "\\" || (trimmed.len() == 2 && trimmed.ends_with(':')) {
        return true;
    }
    let blocked_exact = [
        r"c:\windows",
        r"c:\windows\system32",
        r"c:\program files",
        r"c:\program files (x86)",
        r"c:\programdata",
        r"c:\users",
        r"\etc",
        r"\usr",
        r"\bin",
        r"\sbin",
        r"\var",
        r"\lib",
        r"\boot",
        r"\root",
        r"\system",
    ];
    if blocked_exact.contains(&trimmed) {
        return true;
    }
    if trimmed.starts_with(r"c:\windows\") {
        return true;
    }
    false
}

pub fn validate_detected_install_dir(
    candidate: &Path,
    expected_exe: &str,
    manifest_filename: &str,
) -> Option<PathBuf> {
    let raw = candidate.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return None;
    }
    if !candidate.is_absolute() {
        return None;
    }
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return None;
        }
    }
    let meta = fs::symlink_metadata(candidate).ok()?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return None;
    }
    let canon = strip_verbatim_prefix(&fs::canonicalize(candidate).ok()?);
    if is_forbidden_system_dir(&canon) {
        return None;
    }

    let has_manifest = fs::symlink_metadata(canon.join(manifest_filename))
        .map(|m| !m.file_type().is_symlink() && m.is_file())
        .unwrap_or(false);
    let has_exe = fs::symlink_metadata(canon.join(expected_exe))
        .map(|m| !m.file_type().is_symlink() && m.is_file())
        .unwrap_or(false);

    if !has_manifest && !has_exe {
        return None;
    }

    Some(canon)
}

fn read_manifest_version(dir: &Path, manifest_filename: &str) -> Option<String> {
    let manifest_path = dir.join(manifest_filename);
    let meta = fs::symlink_metadata(&manifest_path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let raw = fs::read_to_string(&manifest_path).ok()?;
    let parsed: MinimalManifest = serde_json::from_str(&raw).ok()?;
    if is_safe_version_string(&parsed.version) {
        Some(parsed.version.trim().to_string())
    } else {
        None
    }
}

pub fn detect_from_manifest_in_dir(
    dir: &Path,
    expected_exe: &str,
    manifest_filename: &str,
) -> Option<ExistingInstall> {
    let valid_dir = validate_detected_install_dir(dir, expected_exe, manifest_filename)?;
    let version = read_manifest_version(&valid_dir, manifest_filename)?;
    Some(ExistingInstall {
        installed_version: version,
        install_dir: valid_dir.to_string_lossy().to_string(),
        source: "manifest".to_string(),
    })
}

#[cfg(windows)]
fn detect_from_hkcu_registry(
    uninstall_reg_subkey: &str,
    expected_exe: &str,
    manifest_filename: &str,
) -> Option<ExistingInstall> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey_with_flags(uninstall_reg_subkey, KEY_READ).ok()?;
    let loc: String = key.get_value("InstallLocation").ok()?;
    let valid_dir = validate_detected_install_dir(Path::new(loc.trim()), expected_exe, manifest_filename)?;

    let reg_ver = key
        .get_value::<String, _>("DisplayVersion")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| is_safe_version_string(s));

    let version = reg_ver.or_else(|| read_manifest_version(&valid_dir, manifest_filename))?;
    Some(ExistingInstall {
        installed_version: version,
        install_dir: valid_dir.to_string_lossy().to_string(),
        source: "registry".to_string(),
    })
}

#[cfg(not(windows))]
fn detect_from_hkcu_registry(
    _uninstall_reg_subkey: &str,
    _expected_exe: &str,
    _manifest_filename: &str,
) -> Option<ExistingInstall> {
    None
}

pub fn detect_existing_install(
    uninstall_reg_subkey: &str,
    default_dir: &Path,
    expected_exe: &str,
    manifest_filename: &str,
) -> Option<ExistingInstall> {
    detect_from_hkcu_registry(uninstall_reg_subkey, expected_exe, manifest_filename)
        .or_else(|| detect_from_manifest_in_dir(default_dir, expected_exe, manifest_filename))
}

pub fn validate_exe_image_name(exe_name: &str) -> Result<(), String> {
    if exe_name.is_empty() || exe_name.len() > 64 {
        return Err("Executable image name is invalid".to_string());
    }
    if !exe_name.to_ascii_lowercase().ends_with(".exe") {
        return Err("Executable image name must end with .exe".to_string());
    }
    if !exe_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return Err("Executable image name contains disallowed characters".to_string());
    }
    Ok(())
}

#[cfg(windows)]
fn is_process_running_windows(exe_name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let filter = format!("IMAGENAME eq {}", exe_name);
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", &filter, "/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return false;
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let target_lower = exe_name.to_ascii_lowercase();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some(image) = rest.split('"').next() {
                if image.to_ascii_lowercase() == target_lower {
                    return true;
                }
            }
        }
    }
    false
}

pub fn is_app_open(exe_name: &str, installed_exe: &Path) -> bool {
    if validate_exe_image_name(exe_name).is_err() || !installed_exe.is_file() {
        return false;
    }
    let locked = fs::OpenOptions::new().write(true).open(installed_exe).is_err();
    #[cfg(windows)]
    {
        locked && is_process_running_windows(exe_name)
    }
    #[cfg(not(windows))]
    {
        let _ = locked;
        false
    }
}

pub fn prune_obsolete_tracked_files(canon_root: &Path, old_files: &[String], new_files: &[String]) -> usize {
    let keep: BTreeSet<PathBuf> = new_files
        .iter()
        .filter_map(|f| {
            let p = PathBuf::from(f);
            let resolved = if p.is_absolute() { p } else { canon_root.join(p) };
            fs::canonicalize(&resolved).ok().map(|c| strip_verbatim_prefix(&c))
        })
        .collect();

    let mut removed = 0usize;
    for old in old_files {
        let p = PathBuf::from(old);
        let resolved = if p.is_absolute() { p } else { canon_root.join(p) };
        let Ok(meta) = fs::symlink_metadata(&resolved) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Ok(canon_old) = fs::canonicalize(&resolved).map(|c| strip_verbatim_prefix(&c)) else {
            continue;
        };
        if !canon_old.starts_with(canon_root) || keep.contains(&canon_old) {
            continue;
        }
        if fs::remove_file(&canon_old).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn semver_comparison_handles_update_repair_downgrade_and_prerelease() {
        assert_eq!(compare_semver("1.1.0", "1.1.2"), Some(Ordering::Less));
        assert_eq!(compare_semver("v1.1.2", "1.1.2"), Some(Ordering::Equal));
        assert_eq!(compare_semver("1.2.0", "1.1.2"), Some(Ordering::Greater));
        assert_eq!(compare_semver("1.1.2-rc.1", "1.1.2"), Some(Ordering::Less));
        assert_eq!(compare_semver("1.1.2", "1.1.2-rc.1"), Some(Ordering::Greater));
        assert_eq!(compare_semver("not-a-version", "1.1.2"), None);
    }

    #[test]
    fn determine_mode_classifies_all_four_states_and_malformed_fallback() {
        assert_eq!(determine_install_mode(None, "1.1.2"), InstallMode::Install);
        assert_eq!(determine_install_mode(Some("1.1.0"), "1.1.2"), InstallMode::Update);
        assert_eq!(determine_install_mode(Some("1.1.2"), "1.1.2"), InstallMode::Repair);
        assert_eq!(determine_install_mode(Some("1.3.0"), "1.1.2"), InstallMode::Downgrade);
        assert_eq!(determine_install_mode(Some("corrupt"), "1.1.2"), InstallMode::Repair);
    }

    #[test]
    fn validate_detected_install_dir_rejects_tampered_and_non_app_paths() {
        let tmp = TempDir::new().unwrap();
        assert!(validate_detected_install_dir(tmp.path(), "app.exe", "install-manifest.json").is_none());
        assert!(validate_detected_install_dir(Path::new("relative/dir"), "app.exe", "install-manifest.json")
            .is_none());
        let traversal = tmp.path().join("..").join(tmp.path().file_name().unwrap());
        assert!(validate_detected_install_dir(&traversal, "app.exe", "install-manifest.json").is_none());
        assert!(is_forbidden_system_dir(Path::new(r"C:\Windows\System32")));
        assert!(is_forbidden_system_dir(Path::new(r"C:\Program Files")));
        assert!(is_forbidden_system_dir(Path::new("/")));

        fs::write(tmp.path().join("app.exe"), b"MZ").unwrap();
        assert!(validate_detected_install_dir(tmp.path(), "app.exe", "install-manifest.json").is_some());
    }

    #[cfg(unix)]
    #[test]
    fn validate_detected_install_dir_rejects_symlink_dir() {
        let tmp = TempDir::new().unwrap();
        let real = tmp.path().join("real");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("app.exe"), b"MZ").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(validate_detected_install_dir(&link, "app.exe", "install-manifest.json").is_none());
    }

    #[test]
    fn detect_from_manifest_reads_valid_version_and_rejects_corrupt() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("StudioApp");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("install-manifest.json"), r#"{"version":"1.0.5"}"#).unwrap();

        let found = detect_from_manifest_in_dir(&dir, "app.exe", "install-manifest.json").unwrap();
        assert_eq!(found.installed_version, "1.0.5");
        assert_eq!(found.source, "manifest");

        fs::write(dir.join("install-manifest.json"), "not json").unwrap();
        assert!(detect_from_manifest_in_dir(&dir, "app.exe", "install-manifest.json").is_none());
    }

    #[test]
    fn validate_exe_image_name_rejects_injection_and_wildcards() {
        assert!(validate_exe_image_name("assetbay.exe").is_ok());
        assert!(validate_exe_image_name("botforge.exe").is_ok());
        assert!(validate_exe_image_name("*.exe").is_err());
        assert!(validate_exe_image_name(r"C:\app.exe").is_err());
        assert!(validate_exe_image_name("app.exe & calc.exe").is_err());
        assert!(validate_exe_image_name("app.bat").is_err());
    }

    #[test]
    fn prune_obsolete_tracked_files_preserves_user_data_and_new_files() {
        let tmp = TempDir::new().unwrap();
        let root = strip_verbatim_prefix(&fs::canonicalize(tmp.path()).unwrap());
        let old_obsolete = root.join("old_helper.txt");
        let kept_new = root.join("app.exe");
        let user_data = root.join("user-projects.db");

        fs::write(&old_obsolete, b"old").unwrap();
        fs::write(&kept_new, b"new").unwrap();
        fs::write(&user_data, b"precious").unwrap();

        let removed = prune_obsolete_tracked_files(
            &root,
            &[old_obsolete.to_string_lossy().to_string(), kept_new.to_string_lossy().to_string()],
            &[kept_new.to_string_lossy().to_string()],
        );
        assert_eq!(removed, 1);
        assert!(!old_obsolete.exists());
        assert!(kept_new.exists());
        assert!(user_data.exists(), "Untracked user data must never be deleted");
    }
}
