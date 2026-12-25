use crate::paths::reject_symlink;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_NUMBER: AtomicU64 = AtomicU64::new(1);

pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    put_atomic(path, |tmp| fs::write(tmp, bytes))
}

pub fn copy_file_atomic(from: &Path, path: &Path) -> Result<(), String> {
    put_atomic(path, |tmp| fs::copy(from, tmp).map(|_| ()))
}

fn put_atomic(path: &Path, put: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<(), String> {
    reject_symlink(path)?;
    let tmp_name = format!(
        ".{}.tmp.{}.{}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
        std::process::id(),
        TEMP_FILE_NUMBER.fetch_add(1, Ordering::Relaxed)
    );
    let tmp_path = path.with_file_name(tmp_name);
    put(&tmp_path).and_then(|_| fs::rename(&tmp_path, path)).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Could not save '{}': {}", path.display(), e)
    })
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
    }
    let payload =
        serde_json::to_vec_pretty(value).map_err(|e| format!("JSON serialization failed: {}", e))?;
    write_file_atomic(path, &payload)
}

pub fn read_json_or_keep_broken<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Some(value),
        Err(_) => {
            let mut kept = path.as_os_str().to_os_string();
            kept.push(".broken");
            let _ = fs::write(kept, &bytes);
            None
        }
    }
}
