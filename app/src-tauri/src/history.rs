use crate::files::{read_json_or_keep_broken, write_json_atomic};
use crate::paths::{canonicalize_clean, reject_symlink, validate_child_file};
use crate::thumbnails::evict_thumbnail_cache;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

const INDEX_FILENAME: &str = "history.json";

const RECORDING_PREFIX: &str = ".snapclip-recording-";
const TRIM_PREFIX: &str = ".snapclip-trim-";

static INDEX_LOCK: Mutex<()> = Mutex::new(());
const MAX_HISTORY_FILE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureKind {
    Png,
    Gif,
    Mp4,
}

impl CaptureKind {
    pub fn extension(&self) -> &'static str {
        match self {
            CaptureKind::Png => "png",
            CaptureKind::Gif => "gif",
            CaptureKind::Mp4 => "mp4",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    pub filename: String,
    pub path: String,
    pub mode: String,
    pub kind: CaptureKind,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistoryIndex {
    pub version: u32,
    pub items: Vec<HistoryItem>,
}

pub fn load_index(captures_dir: &Path) -> HistoryIndex {
    read_json_or_keep_broken(&captures_dir.join(INDEX_FILENAME))
        .unwrap_or(HistoryIndex { version: 1, items: Vec::new() })
}

fn sanitize_mode_slug(mode: &str) -> String {
    let slug: String =
        mode.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "capture".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn new_recording_file(captures_dir: &Path) -> Result<PathBuf, String> {
    new_video_file(captures_dir, RECORDING_PREFIX)
}

/// Named apart from recordings, so neither one clears the other away.
pub fn new_trim_file(captures_dir: &Path) -> Result<PathBuf, String> {
    new_video_file(captures_dir, TRIM_PREFIX)
}

/// An empty spot for a video being made, after clearing away earlier ones that never finished.
fn new_video_file(captures_dir: &Path, prefix: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(captures_dir).map_err(|e| format!("Failed to create captures dir: {}", e))?;
    let dir = canonicalize_clean(captures_dir)?;
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            let _ = fs::remove_file(entry.path());
        }
    }
    let number = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(dir.join(format!("{}{}-{}.mp4", prefix, Local::now().timestamp_millis(), number)))
}

pub fn save_capture_to_history(
    captures_dir: &Path,
    mode: &str,
    kind: CaptureKind,
    width: u32,
    height: u32,
    bytes: &[u8],
    retention_cap: Option<usize>,
) -> Result<HistoryItem, String> {
    add_to_history(captures_dir, mode, kind, (width, height), (retention_cap, None), |target| {
        fs::write(target, bytes)
    })
}

pub fn move_recording_to_history(
    captures_dir: &Path,
    recording: &Path,
    size: (u32, u32),
    retention_cap: Option<usize>,
    keep: Option<&str>,
) -> Result<HistoryItem, String> {
    add_to_history(captures_dir, "video", CaptureKind::Mp4, size, (retention_cap, keep), |target| {
        fs::rename(recording, target).or_else(|_| {
            fs::copy(recording, target)?;
            fs::remove_file(recording)
        })
    })
}

fn add_to_history(
    captures_dir: &Path,
    mode: &str,
    kind: CaptureKind,
    (width, height): (u32, u32),
    (retention_cap, keep): (Option<usize>, Option<&str>),
    put: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<HistoryItem, String> {
    fs::create_dir_all(captures_dir).map_err(|e| format!("Failed to create captures dir: {}", e))?;
    let clean_dir = canonicalize_clean(captures_dir)?;
    let now = Local::now();
    let ext = kind.extension();
    let slug = sanitize_mode_slug(mode);
    let base_stamp = now.format("%Y-%m-%d_%H-%M-%S").to_string();

    let mut filename = format!("{}_{}.{}", base_stamp, slug, ext);
    let mut target = clean_dir.join(&filename);
    let mut suffix = 1u32;
    while target.exists() {
        filename = format!("{}_{}_{}.{}", base_stamp, slug, suffix, ext);
        target = clean_dir.join(&filename);
        suffix += 1;
    }

    reject_symlink(&target)?;
    put(&target).map_err(|e| format!("Failed to write capture: {}", e))?;
    let byte_size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);

    let item = HistoryItem {
        id: format!("{}-{}", now.timestamp_millis(), ID_SEQ.fetch_add(1, Ordering::Relaxed)),
        filename: filename.clone(),
        path: target.to_string_lossy().to_string(),
        mode: slug,
        kind,
        width,
        height,
        byte_size,
        created_at: now.to_rfc3339(),
    };

    let _one_at_a_time = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut idx = load_index(&clean_dir);
    idx.version = 1;
    idx.items.insert(0, item.clone());

    if let Some(cap) = retention_cap {
        let cap = cap.max(1);
        while idx.items.len() > cap {
            // The newest item stays, and so does the one it was made from.
            let Some(oldest) = idx.items.iter().rposition(|it| Some(it.id.as_str()) != keep) else {
                break;
            };
            if oldest == 0 {
                break;
            }
            {
                let old = idx.items.remove(oldest);
                let old_path = PathBuf::from(&old.path);
                if let Ok(valid) = validate_child_file(&clean_dir, &old_path) {
                    let _ = fs::remove_file(valid);
                }
            }
        }
    }

    write_json_atomic(&clean_dir.join(INDEX_FILENAME), &idx)?;
    Ok(item)
}

pub fn delete_history_item(captures_dir: &Path, id: &str) -> Result<bool, String> {
    let clean_dir = canonicalize_clean(captures_dir)?;
    let _one_at_a_time = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut idx = load_index(&clean_dir);
    let pos = idx.items.iter().position(|it| it.id == id);
    let Some(i) = pos else {
        return Ok(false);
    };
    let removed = idx.items.remove(i);
    evict_thumbnail_cache(&removed.id);
    let target = PathBuf::from(&removed.path);
    if target.exists() {
        let valid = validate_child_file(&clean_dir, &target)?;
        fs::remove_file(valid).map_err(|e| format!("Failed to delete capture file: {}", e))?;
    }
    write_json_atomic(&clean_dir.join(INDEX_FILENAME), &idx)?;
    Ok(true)
}

fn valid_history_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 {
        return Err("Invalid history item id".to_string());
    }
    if id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || id.contains(':')
        || id.chars().any(|c| c.is_control())
    {
        return Err("Invalid history item id".to_string());
    }
    Ok(())
}

pub fn resolve_history_file(captures_dir: &Path, id: &str) -> Result<(HistoryItem, PathBuf), String> {
    valid_history_id(id)?;
    if !captures_dir.exists() {
        return Err("Captures folder not found".to_string());
    }
    let clean_dir = canonicalize_clean(captures_dir)?;
    let idx = load_index(&clean_dir);
    let item = idx
        .items
        .into_iter()
        .find(|it| it.id == id)
        .ok_or_else(|| format!("Capture '{}' is no longer in history", id))?;
    let stored = PathBuf::from(&item.path);
    let candidate = if stored.exists() {
        stored
    } else {
        let fname = Path::new(&item.filename);
        if fname.components().count() != 1 || item.filename.contains("..") {
            return Err("Invalid history filename".to_string());
        }
        clean_dir.join(fname)
    };
    if !candidate.exists() {
        return Err(format!("Capture file '{}' is missing on disk", item.filename));
    }
    let valid = validate_child_file(&clean_dir, &candidate)
        .map_err(|e| format!("Capture file '{}' failed safety check: {}", item.filename, e))?;
    let ext = valid.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if ext != item.kind.extension() {
        return Err("History item has the wrong file type".to_string());
    }
    let meta = fs::metadata(&valid).map_err(|e| format!("Cannot stat capture: {}", e))?;
    if item.kind != CaptureKind::Mp4 && meta.len() > MAX_HISTORY_FILE_BYTES {
        return Err("Capture file is too large to open".to_string());
    }
    Ok((item, valid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::write_file_atomic;
    use tempfile::tempdir;

    #[test]
    fn atomic_history_index_and_retention_cap_work() {
        let dir = tempdir().unwrap();

        let item1 =
            save_capture_to_history(dir.path(), "region", CaptureKind::Png, 1280, 720, b"png-1", Some(2))
                .unwrap();
        let item2 =
            save_capture_to_history(dir.path(), "window", CaptureKind::Png, 800, 600, b"png-2", Some(2))
                .unwrap();
        let item3 =
            save_capture_to_history(dir.path(), "clip", CaptureKind::Gif, 640, 480, b"GIF89a-3", Some(2))
                .unwrap();

        assert!(item1.filename.ends_with("_region.png"));
        assert!(item3.filename.ends_with("_clip.gif"));

        let idx = load_index(dir.path());
        assert_eq!(idx.items.len(), 2);
        assert_eq!(idx.items[0].id, item3.id);
        assert_eq!(idx.items[1].id, item2.id);
        assert!(!Path::new(&item1.path).exists());
        assert!(Path::new(&item2.path).exists());
        assert!(Path::new(&item3.path).exists());

        assert!(delete_history_item(dir.path(), &item2.id).unwrap());
        assert!(!Path::new(&item2.path).exists());
        assert_eq!(load_index(dir.path()).items.len(), 1);
    }

    #[test]
    fn a_trim_never_pushes_out_its_original_or_a_recording() {
        let dir = tempdir().unwrap();
        let recording = new_recording_file(dir.path()).unwrap();
        fs::write(&recording, b"video").unwrap();
        let trimming = new_trim_file(dir.path()).unwrap();
        fs::write(&trimming, b"cut").unwrap();
        assert!(recording.exists());
        let original = move_recording_to_history(dir.path(), &recording, (2, 2), Some(1), None).unwrap();
        new_recording_file(dir.path()).unwrap();
        assert!(trimming.exists());
        let cut =
            move_recording_to_history(dir.path(), &trimming, (2, 2), Some(1), Some(&original.id)).unwrap();
        assert!(Path::new(&original.path).exists() && Path::new(&cut.path).exists());
        assert_eq!(load_index(dir.path()).items.len(), 2);
    }

    #[test]
    fn captures_saved_at_the_same_moment_all_end_up_in_history() {
        let dir = tempdir().unwrap();
        std::thread::scope(|s| {
            for i in 0..12u32 {
                let path = dir.path();
                s.spawn(move || {
                    let mode = format!("t{}", i);
                    save_capture_to_history(path, &mode, CaptureKind::Png, 1, 1, b"x", None).unwrap();
                });
            }
        });
        assert_eq!(load_index(dir.path()).items.len(), 12);
    }

    #[test]
    fn unreadable_files_are_kept_and_saving_leaves_no_extras() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("history.json");
        fs::write(&file, b"{ not json").unwrap();
        assert!(load_index(dir.path()).items.is_empty());
        assert_eq!(fs::read(dir.path().join("history.json.broken")).unwrap(), b"{ not json");

        let pic = dir.path().join("pic.png");
        fs::write(&pic, b"old").unwrap();
        write_file_atomic(&pic, b"new").unwrap();
        assert_eq!(fs::read(&pic).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }
}
