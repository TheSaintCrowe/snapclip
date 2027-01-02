use super::capture::CaptureResponse;
use super::in_background;
use crate::clipboard::{copy_file_to_clipboard, copy_rgba_and_png_to_clipboard};
use crate::files::write_file_atomic;
use crate::gif_encoder::{clip_from_video, encode_clip, DISCORD_MAX_BYTES, LARGEST_GIF_BYTES};
use crate::history::{
    move_recording_to_history, new_trim_file, resolve_history_file, save_capture_to_history, CaptureKind,
    HistoryItem,
};
use crate::paths::validate_export_path;
use crate::redact::{apply_destructive_redactions, decode_png_to_rgba, encode_rgba_to_png, RedactionRegion};
use crate::settings::AppSettings;
use crate::state::current_settings;
use crate::thumbnails::video_poster;
use crate::video::trim;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPngRequest {
    pub png_base64: String,
    pub redactions: Vec<RedactionRegion>,
    pub dest_path: Option<String>,
    pub copy_to_clipboard: bool,
    pub save_to_history: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPngResponse {
    pub byte_size: usize,
    pub saved_path: Option<String>,
    pub history_item: Option<HistoryItem>,
    pub copied: bool,
}

#[tauri::command]
pub async fn export_annotated_png(
    app: AppHandle,
    req: ExportPngRequest,
) -> Result<ExportPngResponse, String> {
    in_background(move || export_png(&current_settings(&app)?, req)).await
}

fn export_png(settings: &AppSettings, req: ExportPngRequest) -> Result<ExportPngResponse, String> {
    let stripped = req.png_base64.strip_prefix("data:image/png;base64,").unwrap_or(&req.png_base64);
    let raw_png = B64.decode(stripped).map_err(|e| format!("Invalid base64 PNG: {}", e))?;
    let mut rgba = decode_png_to_rgba(&raw_png)?;

    if !req.redactions.is_empty() {
        apply_destructive_redactions(&mut rgba, &req.redactions);
    }

    let final_png = encode_rgba_to_png(&rgba)?;
    let mut copied = false;
    if req.copy_to_clipboard {
        copy_rgba_and_png_to_clipboard(&rgba, Some(&final_png))?;
        copied = true;
    }

    let mut saved_path = None;
    if let Some(dest) = req.dest_path {
        let valid_dest = validate_export_path(Path::new(&dest))?;
        write_file_atomic(&valid_dest, &final_png)?;
        saved_path = Some(valid_dest.to_string_lossy().to_string());
    }

    let mut history_item = None;
    if req.save_to_history {
        let item = save_capture_to_history(
            Path::new(&settings.captures_dir),
            "annotated",
            CaptureKind::Png,
            rgba.width(),
            rgba.height(),
            &final_png,
            settings.retention_cap,
        )?;
        history_item = Some(item);
    }

    Ok(ExportPngResponse { byte_size: final_png.len(), saved_path, history_item, copied })
}

static GIF_EXPORT: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn export_gif(
    app: AppHandle,
    id: String,
    from_ms: u64,
    to_ms: u64,
) -> Result<Option<CaptureResponse>, String> {
    let number = GIF_EXPORT.fetch_add(1, Ordering::SeqCst) + 1;
    in_background(move || make_gif(&app, &id, (from_ms, to_ms), number)).await
}

#[tauri::command]
pub fn cancel_gif_export() {
    GIF_EXPORT.fetch_add(1, Ordering::SeqCst);
}

fn make_gif(
    app: &AppHandle,
    id: &str,
    part: (u64, u64),
    number: u64,
) -> Result<Option<CaptureResponse>, String> {
    let settings = current_settings(app)?;
    let (item, video) = resolve_history_file(Path::new(&settings.captures_dir), id)?;
    if item.kind != CaptureKind::Mp4 {
        return Err("Only videos can become GIFs".to_string());
    }
    let mut shown = String::new();
    let mut tell = |text: String| {
        if text != shown {
            let _ = app.emit_to("main", "snapclip:gif-progress", &text);
            shown = text;
        }
        GIF_EXPORT.load(Ordering::SeqCst) == number
    };
    let reading = |p| tell(format!("Reading the video {}%", p));
    let Some(clip) = clip_from_video(&video, part, settings.default_gif_fps, reading)? else {
        return Ok(None);
    };
    let max_bytes = if settings.discord_gif_target { DISCORD_MAX_BYTES } else { LARGEST_GIF_BYTES };
    let making = |attempt, p| {
        tell(format!("{} {}%", if attempt > 1 { "Making it smaller" } else { "Making the GIF" }, p))
    };
    let Some(gif) = encode_clip(&clip, max_bytes, making)? else {
        return Ok(None);
    };
    let settings = current_settings(app)?;
    let item = save_capture_to_history(
        Path::new(&settings.captures_dir),
        "clip",
        CaptureKind::Gif,
        gif.width,
        gif.height,
        &gif.bytes,
        settings.retention_cap,
    )?;
    let _ = app.emit("snapclip:history-updated", &item);
    let copied = settings.auto_copy_on_capture && copy_file_to_clipboard(Path::new(&item.path)).is_ok();
    Ok(Some(CaptureResponse {
        item,
        data_url: format!("data:image/gif;base64,{}", B64.encode(&gif.bytes)),
        copied_to_clipboard: copied,
    }))
}

static TRIM_EXPORT: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn export_trim(
    app: AppHandle,
    id: String,
    from_ms: u64,
    to_ms: u64,
) -> Result<Option<CaptureResponse>, String> {
    let number = TRIM_EXPORT.fetch_add(1, Ordering::SeqCst) + 1;
    in_background(move || make_trim(&app, &id, (from_ms, to_ms), number)).await
}

#[tauri::command]
pub fn cancel_trim_export() {
    TRIM_EXPORT.fetch_add(1, Ordering::SeqCst);
}

fn make_trim(
    app: &AppHandle,
    id: &str,
    part: (u64, u64),
    number: u64,
) -> Result<Option<CaptureResponse>, String> {
    let settings = current_settings(app)?;
    let mut shown = None;
    let tell = |percent| {
        if shown != Some(percent) {
            let _ = app.emit_to("main", "snapclip:trim-progress", format!("Trimming {}%", percent));
            shown = Some(percent);
        }
    };
    let wanted = || TRIM_EXPORT.load(Ordering::SeqCst) == number;
    let dir = Path::new(&settings.captures_dir);
    let Some(item) = trim_into_history(dir, id, part, settings.retention_cap, wanted, tell)? else {
        return Ok(None);
    };
    let _ = app.emit("snapclip:history-updated", &item);
    let path = Path::new(&item.path);
    let copied = current_settings(app)?.auto_copy_on_capture && copy_file_to_clipboard(path).is_ok();
    let data_url = video_poster(path)?;
    Ok(Some(CaptureResponse { item, data_url, copied_to_clipboard: copied }))
}

/// Saves part of a video in history as a new one. `None` when it was no longer wanted.
fn trim_into_history(
    captures_dir: &Path,
    id: &str,
    part: (u64, u64),
    retention_cap: Option<usize>,
    wanted: impl Fn() -> bool,
    mut progress: impl FnMut(u32),
) -> Result<Option<HistoryItem>, String> {
    let (item, video) = resolve_history_file(captures_dir, id)?;
    if item.kind != CaptureKind::Mp4 {
        return Err("Only videos can be trimmed".to_string());
    }
    let file = new_trim_file(captures_dir)?;
    let made = trim(&video, &file, part, |percent| {
        progress(percent);
        wanted()
    })?;
    let Some(size) = made else {
        return Ok(None);
    };
    // Cancel pressed while the last bit was being written.
    if !wanted() {
        let _ = std::fs::remove_file(&file);
        return Ok(None);
    }
    move_recording_to_history(captures_dir, &file, size, retention_cap, Some(id))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&file);
        })
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::load_index;
    use crate::video::{VideoReader, VideoWriter, TICKS_PER_SECOND};
    use std::cell::Cell;

    fn files(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn a_trim_lands_in_history_and_a_stopped_one_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let recording = crate::history::new_recording_file(dir).unwrap();
        let mut video = VideoWriter::create(&recording, 320, 240, 30).unwrap();
        for n in 0..90 {
            video.picture(&vec![128; 320 * 240 * 3 / 2], n * TICKS_PER_SECOND / 30).unwrap();
        }
        video.sound(&vec![0; 48_000 * 3 * 2], 0).unwrap();
        video.finish().unwrap();
        let original = move_recording_to_history(dir, &recording, (320, 240), None, None).unwrap();
        let bytes = std::fs::read(&original.path).unwrap();
        let (id, before) = (original.id.as_str(), files(dir));

        // Stopped part way, and stopped just as the last picture was written.
        let calls = Cell::new(0);
        let early = || {
            calls.set(calls.get() + 1);
            calls.get() < 10
        };
        assert!(trim_into_history(dir, id, (500, 2500), None, early, |_| {}).unwrap().is_none());
        let done = Cell::new(false);
        let late = |percent| done.set(done.get() || percent == 100);
        assert!(trim_into_history(dir, id, (500, 2500), None, || !done.get(), late).unwrap().is_none());
        assert!(trim_into_history(dir, id, (2000, 1000), None, || true, |_| {}).is_err());
        assert!(trim_into_history(dir, "gone", (0, 1000), None, || true, |_| {}).is_err());
        assert_eq!((files(dir), load_index(dir).items.len()), (before, 1));

        let cut = trim_into_history(dir, id, (500, 2500), Some(1), || true, |_| {}).unwrap().unwrap();
        let items = load_index(dir).items;
        assert_eq!((items.len(), &items[0].id, &items[1].id), (2, &cut.id, &original.id));
        assert_eq!((cut.kind, cut.width, cut.height), (CaptureKind::Mp4, 320, 240));
        let length = VideoReader::open(Path::new(&cut.path)).unwrap().duration_ms;
        assert!((1970..=2060).contains(&length), "{length}");
        assert_eq!(std::fs::read(&original.path).unwrap(), bytes);
        assert_eq!(files(dir), before + 1);
    }
}
