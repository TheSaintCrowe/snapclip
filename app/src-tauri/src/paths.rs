use std::fs;
use std::path::{Component, Path, PathBuf};

pub fn strip_win_extended_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{}", rest));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    p.to_path_buf()
}

pub fn canonicalize_clean(path: &Path) -> Result<PathBuf, String> {
    let canon =
        fs::canonicalize(path).map_err(|e| format!("Failed to canonicalize '{}': {}", path.display(), e))?;
    Ok(strip_win_extended_prefix(&canon))
}

pub fn reject_symlink(path: &Path) -> Result<(), String> {
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Path traversal ('..') is not allowed".to_string());
        }
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!("Refusing symlink path: {}", path.display()));
        }
    }
    Ok(())
}

pub fn validate_child_file(root_dir: &Path, target: &Path) -> Result<PathBuf, String> {
    reject_symlink(target)?;
    let canon_root = canonicalize_clean(root_dir)?;
    let canon_target = canonicalize_clean(target)?;
    if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
        return Err(format!(
            "Target '{}' escapes allowed directory '{}'",
            canon_target.display(),
            canon_root.display()
        ));
    }
    let meta = fs::symlink_metadata(&canon_target).map_err(|e| format!("Cannot stat target: {}", e))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Target must be a regular non-symlink file".to_string());
    }
    Ok(canon_target)
}

pub fn validate_export_path(dest: &Path) -> Result<PathBuf, String> {
    reject_symlink(dest)?;
    let parent = dest.parent().ok_or_else(|| "Export path has no parent directory".to_string())?;
    reject_symlink(parent)?;
    if !parent.exists() {
        return Err(format!("Export parent directory does not exist: {}", parent.display()));
    }
    let canon_parent = canonicalize_clean(parent)?;
    let file_name = dest.file_name().ok_or_else(|| "Export path has no filename".to_string())?;
    let clean_dest = canon_parent.join(file_name);
    if let Ok(meta) = fs::symlink_metadata(&clean_dest) {
        if meta.file_type().is_symlink() {
            return Err(format!("Refusing to overwrite symlink: {}", clean_dest.display()));
        }
    }
    Ok(clean_dest)
}

pub fn default_captures_dir() -> PathBuf {
    app_config_dir().join("captures")
}

pub fn separate_profile() -> Option<PathBuf> {
    std::env::var_os("SNAPCLIP_DATA_DIR").map(PathBuf::from).filter(|p| p.is_absolute())
}

pub fn app_config_dir() -> PathBuf {
    if let Some(dir) = separate_profile() {
        return dir;
    }
    let base = dirs::data_local_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    base.join("SnapClip")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn strip_prefix_removes_extended_windows_prefix() {
        let clean = |p: &str| strip_win_extended_prefix(Path::new(p));
        assert_eq!(clean(r"\\?\C:\Pics\shot.png"), PathBuf::from(r"C:\Pics\shot.png"));
        assert_eq!(clean(r"\\?\UNC\server\share\a.png"), PathBuf::from(r"\\server\share\a.png"));
        assert_eq!(clean(r"C:\Pics\shot.png"), PathBuf::from(r"C:\Pics\shot.png"));
    }

    #[cfg(windows)]
    #[test]
    fn files_recorded_by_older_versions_with_the_long_prefix_still_work() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("old shot.png"), b"x").unwrap();
        let old_dir = fs::canonicalize(dir.path()).unwrap();
        assert!(old_dir.to_string_lossy().starts_with(r"\\?\"));
        let found = validate_child_file(&old_dir, &old_dir.join("old shot.png")).unwrap();
        assert!(!found.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(validate_child_file(dir.path(), &old_dir.join("old shot.png")).unwrap(), found);
    }

    #[test]
    fn canonicalize_clean_resolves_real_dir() {
        let dir = tempdir().unwrap();
        let clean = canonicalize_clean(dir.path()).unwrap();
        assert!(clean.is_dir());
        assert!(!clean.to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn symlink_and_traversal_paths_are_rejected() {
        let dir = tempdir().unwrap();
        let real_file = dir.path().join("shot.png");
        fs::write(&real_file, b"pngdata").unwrap();

        assert!(validate_child_file(dir.path(), &real_file).is_ok());

        let escaped = dir.path().join("..").join("outside.png");
        assert!(reject_symlink(&escaped).is_err());

        #[cfg(unix)]
        {
            let link_path = dir.path().join("link.png");
            std::os::unix::fs::symlink(&real_file, &link_path).unwrap();
            assert!(reject_symlink(&link_path).is_err());
            assert!(validate_child_file(dir.path(), &link_path).is_err());
            assert!(validate_export_path(&link_path).is_err());
        }
    }
}
