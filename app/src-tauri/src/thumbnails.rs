use crate::history::{resolve_history_file, CaptureKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCapturePayload {
    pub id: String,
    pub filename: String,
    pub file_path: String,
    pub mode: String,
    pub kind: CaptureKind,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub data_url: String,
    pub created_at: String,
}

pub const THUMB_DEFAULT_PX: u32 = 200;

pub const THUMB_MIN_PX: u32 = 48;

pub const THUMB_MAX_PX: u32 = 320;

const THUMB_CACHE_MAX_ENTRIES: usize = 160;

type ThumbCache = HashMap<String, (u64, u64, String)>;

fn thumb_cache() -> &'static Mutex<ThumbCache> {
    static CACHE: OnceLock<Mutex<ThumbCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn evict_thumbnail_cache(id: &str) {
    if let Ok(mut c) = thumb_cache().lock() {
        let prefix = format!("{}|", id);
        c.retain(|k, _| !k.starts_with(&prefix));
    }
}

fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

fn b64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn png_data_url(img: &image::RgbImage) -> Result<String, String> {
    let mut out = Cursor::new(Vec::<u8>::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode picture: {}", e))?;
    Ok(format!("data:image/png;base64,{}", b64_encode(&out.into_inner())))
}

pub fn video_poster(path: &Path) -> Result<String, String> {
    let picture = crate::video::look_at(path)?.first_picture;
    let img = image::DynamicImage::from(picture);
    png_data_url(&if img.width().max(img.height()) > 640 { img.thumbnail(640, 640) } else { img }.into_rgb8())
}

pub fn load_history_capture(captures_dir: &Path, id: &str) -> Result<HistoryCapturePayload, String> {
    let (item, valid) = resolve_history_file(captures_dir, id)?;
    if item.kind == CaptureKind::Mp4 {
        return Ok(HistoryCapturePayload {
            data_url: video_poster(&valid)?,
            id: item.id,
            filename: item.filename,
            file_path: valid.to_string_lossy().to_string(),
            mode: item.mode,
            kind: item.kind,
            width: item.width,
            height: item.height,
            byte_size: item.byte_size,
            created_at: item.created_at,
        });
    }
    let bytes = fs::read(&valid).map_err(|e| format!("Failed to read capture: {}", e))?;
    let mime = sniff_mime(&bytes).ok_or_else(|| "Capture file is not a valid PNG or GIF".to_string())?;
    let (w, h) = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to read capture header: {}", e))?
        .into_dimensions()
        .map_err(|e| format!("Failed to read capture dimensions: {}", e))?;
    let kind = if mime == "image/gif" { CaptureKind::Gif } else { CaptureKind::Png };
    Ok(HistoryCapturePayload {
        id: item.id,
        filename: item.filename,
        file_path: valid.to_string_lossy().to_string(),
        mode: item.mode,
        kind,
        width: w,
        height: h,
        byte_size: bytes.len() as u64,
        data_url: format!("data:{};base64,{}", mime, b64_encode(&bytes)),
        created_at: item.created_at,
    })
}

pub fn load_history_thumbnail(captures_dir: &Path, id: &str, max_px: Option<u32>) -> Result<String, String> {
    let max_px = max_px.unwrap_or(THUMB_DEFAULT_PX).clamp(THUMB_MIN_PX, THUMB_MAX_PX);
    let (item, valid) = resolve_history_file(captures_dir, id)?;
    let meta = fs::metadata(&valid).map_err(|e| format!("Cannot stat capture: {}", e))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = format!("{}|{}", id, max_px);
    if let Ok(c) = thumb_cache().lock() {
        if let Some((sz, mt, url)) = c.get(&key) {
            if *sz == meta.len() && *mt == mtime {
                return Ok(url.clone());
            }
        }
    }
    let img = if item.kind == CaptureKind::Mp4 {
        image::DynamicImage::from(crate::video::look_at(&valid)?.first_picture)
    } else {
        let bytes = fs::read(&valid).map_err(|e| format!("Failed to read capture: {}", e))?;
        if sniff_mime(&bytes).is_none() {
            return Err("Capture file is not a valid PNG or GIF".to_string());
        }
        image::load_from_memory(&bytes).map_err(|e| format!("Failed to decode capture: {}", e))?
    };
    let thumb =
        if img.width() > max_px || img.height() > max_px { img.thumbnail(max_px, max_px) } else { img };
    let mut out = Cursor::new(Vec::<u8>::new());
    thumb
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode thumbnail: {}", e))?;
    let url = format!("data:image/png;base64,{}", b64_encode(&out.into_inner()));
    if let Ok(mut c) = thumb_cache().lock() {
        if c.len() >= THUMB_CACHE_MAX_ENTRIES {
            c.clear();
        }
        c.insert(key, (meta.len(), mtime, url.clone()));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::write_json_atomic;
    use crate::history::{delete_history_item, save_capture_to_history, HistoryIndex, HistoryItem};
    use tempfile::tempdir;

    fn png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn gif_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 40, 40, 255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Gif).unwrap();
        out.into_inner()
    }

    fn decode_data_url(url: &str) -> (String, Vec<u8>) {
        use base64::Engine as _;
        let (head, b64) = url.split_once(",").unwrap();
        let mime = head.trim_start_matches("data:").trim_end_matches(";base64").to_string();
        (mime, base64::engine::general_purpose::STANDARD.decode(b64).unwrap())
    }

    #[test]
    fn load_history_capture_returns_full_png_with_real_dimensions() {
        let dir = tempdir().unwrap();
        let bytes = png_bytes(640, 360, [30, 90, 220, 255]);
        let item =
            save_capture_to_history(dir.path(), "region", CaptureKind::Png, 640, 360, &bytes, None).unwrap();
        let got = load_history_capture(dir.path(), &item.id).unwrap();
        assert_eq!(got.id, item.id);
        assert_eq!((got.width, got.height), (640, 360));
        assert_eq!(got.byte_size, bytes.len() as u64);
        assert_eq!(got.kind, CaptureKind::Png);
        let (mime, data) = decode_data_url(&got.data_url);
        assert_eq!(mime, "image/png");
        assert_eq!(data, bytes);
    }

    #[test]
    fn load_history_capture_returns_gif_mime_for_gif() {
        let dir = tempdir().unwrap();
        let bytes = gif_bytes(120, 80);
        let item =
            save_capture_to_history(dir.path(), "clip", CaptureKind::Gif, 120, 80, &bytes, None).unwrap();
        let got = load_history_capture(dir.path(), &item.id).unwrap();
        assert_eq!(got.kind, CaptureKind::Gif);
        assert_eq!((got.width, got.height), (120, 80));
        assert!(got.data_url.starts_with("data:image/gif;base64,"));
        let thumb = load_history_thumbnail(dir.path(), &item.id, Some(64)).unwrap();
        let (mime, data) = decode_data_url(&thumb);
        assert_eq!(mime, "image/png");
        let t = image::load_from_memory(&data).unwrap();
        assert!(t.width() <= 64 && t.height() <= 64);
    }

    #[test]
    fn thumbnail_respects_downscale_ceiling_and_clamps() {
        let dir = tempdir().unwrap();
        let bytes = png_bytes(1920, 1080, [30, 200, 90, 255]);
        let item = save_capture_to_history(dir.path(), "monitor", CaptureKind::Png, 1920, 1080, &bytes, None)
            .unwrap();
        for req in [None, Some(160), Some(1), Some(5000)] {
            let url = load_history_thumbnail(dir.path(), &item.id, req).unwrap();
            let (_, data) = decode_data_url(&url);
            let t = image::load_from_memory(&data).unwrap();
            let ceiling = req.unwrap_or(THUMB_DEFAULT_PX).clamp(THUMB_MIN_PX, THUMB_MAX_PX);
            assert!(
                t.width() <= ceiling && t.height() <= ceiling,
                "req={:?} got {}x{}",
                req,
                t.width(),
                t.height()
            );
            assert_eq!(t.width(), ceiling);
            assert!(data.len() < bytes.len());
        }
        let small = png_bytes(40, 30, [1, 2, 3, 255]);
        let s =
            save_capture_to_history(dir.path(), "region", CaptureKind::Png, 40, 30, &small, None).unwrap();
        let (_, data) = decode_data_url(&load_history_thumbnail(dir.path(), &s.id, Some(200)).unwrap());
        let t = image::load_from_memory(&data).unwrap();
        assert_eq!((t.width(), t.height()), (40, 30));
    }

    #[test]
    fn invalid_ids_and_traversal_are_rejected() {
        let dir = tempdir().unwrap();
        for bad in ["", "../x", "..", "a/b", "a\\b", "C:\\x"] {
            assert!(load_history_capture(dir.path(), bad).is_err(), "id {:?}", bad);
            assert!(load_history_thumbnail(dir.path(), bad, None).is_err(), "id {:?}", bad);
        }
        assert!(load_history_capture(dir.path(), "does-not-exist").is_err());
    }

    #[test]
    fn tampered_index_path_escape_is_rejected() {
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let secret = outside.path().join("outside.png");
        fs::write(&secret, png_bytes(10, 10, [9, 9, 9, 255])).unwrap();
        let idx = HistoryIndex {
            version: 1,
            items: vec![HistoryItem {
                id: "evil-1".into(),
                filename: "outside.png".into(),
                path: secret.to_string_lossy().to_string(),
                mode: "region".into(),
                kind: CaptureKind::Png,
                width: 10,
                height: 10,
                byte_size: 1,
                created_at: "".into(),
            }],
        };
        write_json_atomic(&dir.path().join("history.json"), &idx).unwrap();
        assert!(load_history_capture(dir.path(), "evil-1").is_err());
        assert!(load_history_thumbnail(dir.path(), "evil-1", None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_history_file_is_rejected() {
        let dir = tempdir().unwrap();
        let bytes = png_bytes(20, 20, [5, 5, 5, 255]);
        let item =
            save_capture_to_history(dir.path(), "region", CaptureKind::Png, 20, 20, &bytes, None).unwrap();
        let real = PathBuf::from(&item.path);
        let moved = dir.path().join("real_target.bin");
        fs::rename(&real, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &real).unwrap();
        assert!(load_history_capture(dir.path(), &item.id).is_err());
        assert!(load_history_thumbnail(dir.path(), &item.id, None).is_err());
    }

    #[test]
    fn missing_or_deleted_file_returns_clean_error_and_delete_evicts_cache() {
        let dir = tempdir().unwrap();
        let bytes = png_bytes(300, 200, [7, 7, 7, 255]);
        let item =
            save_capture_to_history(dir.path(), "window", CaptureKind::Png, 300, 200, &bytes, None).unwrap();
        assert!(load_history_thumbnail(dir.path(), &item.id, None).is_ok());
        fs::remove_file(&item.path).unwrap();
        let err = load_history_capture(dir.path(), &item.id).unwrap_err();
        assert!(err.contains("missing"), "{}", err);
        assert!(load_history_thumbnail(dir.path(), &item.id, None).is_err());

        let item2 =
            save_capture_to_history(dir.path(), "window", CaptureKind::Png, 300, 200, &bytes, None).unwrap();
        assert!(load_history_thumbnail(dir.path(), &item2.id, None).is_ok());
        assert!(delete_history_item(dir.path(), &item2.id).unwrap());
        let prefix = format!("{}|", item2.id);
        assert!(!thumb_cache().lock().unwrap().keys().any(|k| k.starts_with(&prefix)));
        assert!(load_history_capture(dir.path(), &item2.id).is_err());
    }
}
