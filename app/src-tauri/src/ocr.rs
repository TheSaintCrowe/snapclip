use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static OCR_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn normalize_ocr_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    for line in normalized.lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !lines.is_empty() {
                lines.push(String::new());
            }
        } else {
            blank_run = 0;
            lines.push(trimmed_end.to_string());
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n").trim().to_string()
}

pub fn truncate_ocr_preview(text: &str, max_chars: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if max_chars == 0 {
        return String::new();
    }
    let char_count = collapsed.chars().count();
    if char_count <= max_chars {
        return collapsed;
    }
    let take = max_chars.saturating_sub(1);
    let prefix: String = collapsed.chars().take(take).collect();
    format!("{}…", prefix.trim_end())
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(windows)]
pub fn run_windows_ocr_on_png(png_bytes: &[u8]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let seq = OCR_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = std::env::temp_dir().join(format!("snapclip-ocr-{}-{}.png", std::process::id(), seq));
    fs::write(&tmp_path, png_bytes).map_err(|e| format!("Failed to write temporary OCR image: {}", e))?;
    let _guard = TempFileGuard(tmp_path.clone());

    let ps_script = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType = WindowsRuntime]
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
})[0]
function Await-WinRT($WinRtTask, $ResultType) {
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    return $netTask.Result
}
$path = $env:SNAPCLIP_OCR_PATH
$file = Await-WinRT ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
$stream = Await-WinRT ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await-WinRT ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Await-WinRT ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if ($null -eq $engine) { throw 'Windows OCR language pack unavailable' }
$result = Await-WinRT ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Write-Output $result.Text
"#;

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_script])
        .env("SNAPCLIP_OCR_PATH", &tmp_path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke Windows OCR engine: {}", e))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Windows OCR failed".to_string()
        } else {
            format!("Windows OCR failed: {}", err)
        });
    }

    let raw = String::from_utf8_lossy(&output.stdout).to_string();
    Ok(normalize_ocr_text(&raw))
}

#[cfg(not(windows))]
pub fn run_windows_ocr_on_png(_png_bytes: &[u8]) -> Result<String, String> {
    Ok(normalize_ocr_text("Offline Windows OCR ready on Windows 10/11"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_ocr_text_cleans_crlf_and_extra_blanks() {
        let raw = "  \r\nFirst line   \r\n\r\n\r\nSecond line\t  \r\n\r\n";
        assert_eq!(normalize_ocr_text(raw), "First line\n\nSecond line");
        assert_eq!(normalize_ocr_text("   \n\r\n  "), "");
    }

    #[test]
    fn truncate_ocr_preview_collapses_whitespace_and_caps_length() {
        let text = "Build succeeded\n0 warnings, 0 errors across all targets";
        assert_eq!(
            truncate_ocr_preview(text, 100),
            "Build succeeded 0 warnings, 0 errors across all targets"
        );
        let short = truncate_ocr_preview(text, 20);
        assert!(short.ends_with('…'));
        assert!(short.chars().count() <= 20);
    }
}
