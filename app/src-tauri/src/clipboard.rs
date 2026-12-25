use image::RgbaImage;
use std::path::Path;

pub fn retry_with_backoff<T, E, F>(attempts: usize, delay: std::time::Duration, mut op: F) -> Result<T, E>
where
    F: FnMut(usize) -> Result<T, E>,
{
    let total = attempts.max(1);
    let mut last_err = None;
    for attempt in 0..total {
        match op(attempt) {
            Ok(val) => return Ok(val),
            Err(err) => {
                last_err = Some(err);
                if attempt + 1 < total && !delay.is_zero() {
                    std::thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err.expect("retry_with_backoff runs at least once"))
}

pub fn build_dib_bytes(img: &RgbaImage) -> Vec<u8> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let header_size = 40usize;
    let pixel_bytes = w * h * 4;
    let mut out = Vec::with_capacity(header_size + pixel_bytes);

    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&(img.width() as i32).to_le_bytes());
    out.extend_from_slice(&(img.height() as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in 0..h {
        let src_y = h - 1 - y;
        for x in 0..w {
            let p = img.get_pixel(x as u32, src_y as u32).0;
            out.push(p[2]);
            out.push(p[1]);
            out.push(p[0]);
            out.push(p[3]);
        }
    }
    out
}

#[cfg(windows)]
const OPEN_CLIPBOARD_ATTEMPTS: usize = 12;
#[cfg(windows)]
const OPEN_CLIPBOARD_RETRY_MS: u64 = 20;

#[cfg(windows)]
unsafe fn open_clipboard_with_retry() -> Result<(), String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::DataExchange::OpenClipboard;

    retry_with_backoff(
        OPEN_CLIPBOARD_ATTEMPTS,
        std::time::Duration::from_millis(OPEN_CLIPBOARD_RETRY_MS),
        |_| {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                Ok(())
            } else {
                Err(format!("Win32 OpenClipboard failed (err={})", GetLastError()))
            }
        },
    )
}

#[cfg(windows)]
unsafe fn set_clipboard_bytes(format: u32, bytes: &[u8], label: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GetLastError, GlobalFree};
    use windows_sys::Win32::System::DataExchange::SetClipboardData;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if hmem.is_null() {
        return Err(format!("Win32 GlobalAlloc({}) failed (err={})", label, GetLastError()));
    }
    let ptr = GlobalLock(hmem) as *mut u8;
    if ptr.is_null() {
        let err = GetLastError();
        GlobalFree(hmem);
        return Err(format!("Win32 GlobalLock({}) failed (err={})", label, err));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
    GlobalUnlock(hmem);

    let res = SetClipboardData(format, hmem as *mut c_void);
    if res.is_null() {
        let err = GetLastError();
        GlobalFree(hmem);
        return Err(format!("Win32 SetClipboardData({}) failed (err={})", label, err));
    }
    Ok(())
}

#[cfg(windows)]
pub fn copy_rgba_and_png_to_clipboard(img: &RgbaImage, png_bytes: Option<&[u8]>) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, RegisterClipboardFormatW,
    };

    const CF_DIB: u32 = 8;
    if img.width() == 0 || img.height() == 0 {
        return Err("Cannot copy empty image to clipboard".to_string());
    }

    let owned_png;
    let png_slice: &[u8] = match png_bytes {
        Some(b) if !b.is_empty() => b,
        _ => {
            owned_png = crate::redact::encode_rgba_to_png(img)?;
            &owned_png
        }
    };
    let dib_bytes = build_dib_bytes(img);

    unsafe {
        open_clipboard_with_retry()?;
        if EmptyClipboard() == 0 {
            let err = GetLastError();
            CloseClipboard();
            return Err(format!("Win32 EmptyClipboard failed (err={})", err));
        }

        let png_fmt_name: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
        let png_fmt = RegisterClipboardFormatW(png_fmt_name.as_ptr());
        let png_res = if png_fmt != 0 {
            set_clipboard_bytes(png_fmt, png_slice, "PNG")
        } else {
            Err(format!("Win32 RegisterClipboardFormatW(PNG) failed (err={})", GetLastError()))
        };

        let dib_res = set_clipboard_bytes(CF_DIB, &dib_bytes, "CF_DIB");

        CloseClipboard();

        dib_res?;
        png_res?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn copy_rgba_to_clipboard(img: &RgbaImage) -> Result<(), String> {
    copy_rgba_and_png_to_clipboard(img, None)
}

#[cfg(windows)]
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard};
    use windows_sys::Win32::UI::Shell::DROPFILES;

    const CF_HDROP: u32 = 15;
    let wide: Vec<u16> =
        path.as_os_str().encode_wide().chain(std::iter::once(0)).chain(std::iter::once(0)).collect();
    let header_size = size_of::<DROPFILES>();
    let mut buf = vec![0u8; header_size + wide.len() * 2];

    unsafe {
        let mut df: DROPFILES = std::mem::zeroed();
        df.pFiles = header_size as u32;
        df.fWide = 1;
        std::ptr::copy_nonoverlapping((&df as *const DROPFILES) as *const u8, buf.as_mut_ptr(), header_size);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            buf.as_mut_ptr().add(header_size),
            wide.len() * 2,
        );

        open_clipboard_with_retry()?;
        if EmptyClipboard() == 0 {
            let err = GetLastError();
            CloseClipboard();
            return Err(format!("Win32 EmptyClipboard failed (err={})", err));
        }
        let res = set_clipboard_bytes(CF_HDROP, &buf, "CF_HDROP");
        CloseClipboard();
        res?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_rgba_and_png_to_clipboard(img: &RgbaImage, _png_bytes: Option<&[u8]>) -> Result<(), String> {
    if img.width() == 0 || img.height() == 0 {
        return Err("Cannot copy empty image to clipboard".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_rgba_to_clipboard(img: &RgbaImage) -> Result<(), String> {
    copy_rgba_and_png_to_clipboard(img, None)
}

#[cfg(not(windows))]
pub fn copy_file_to_clipboard(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard};

    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = Vec::with_capacity(wide.len() * 2);
    for u in wide {
        bytes.extend_from_slice(&u.to_le_bytes());
    }

    unsafe {
        open_clipboard_with_retry()?;
        if EmptyClipboard() == 0 {
            let err = GetLastError();
            CloseClipboard();
            return Err(format!("Win32 EmptyClipboard failed (err={})", err));
        }
        let res = set_clipboard_bytes(CF_UNICODETEXT, &bytes, "CF_UNICODETEXT");
        CloseClipboard();
        res?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_text_to_clipboard(_text: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::time::Duration;

    #[test]
    fn dib_header_and_bottom_up_bgra_pixels_are_exact() {
        let mut img = RgbaImage::new(2, 2);
        img.put_pixel(0, 0, Rgba([255, 10, 20, 255]));
        img.put_pixel(1, 0, Rgba([30, 240, 40, 200]));
        img.put_pixel(0, 1, Rgba([50, 60, 250, 255]));
        img.put_pixel(1, 1, Rgba([255, 255, 255, 128]));

        let dib = build_dib_bytes(&img);
        assert_eq!(dib.len(), 40 + 2 * 2 * 4);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(dib[12..14].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);
        assert_eq!(u32::from_le_bytes(dib[16..20].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(dib[20..24].try_into().unwrap()), 16);

        assert_eq!(&dib[40..44], &[250, 60, 50, 255]);
        assert_eq!(&dib[44..48], &[255, 255, 255, 128]);
        assert_eq!(&dib[48..52], &[20, 10, 255, 255]);
        assert_eq!(&dib[52..56], &[40, 240, 30, 200]);
    }

    #[test]
    fn retry_with_backoff_recovers_from_transient_contention() {
        let mut calls = 0usize;
        let result: Result<&str, &str> = retry_with_backoff(5, Duration::ZERO, |_| {
            calls += 1;
            if calls < 3 {
                Err("locked")
            } else {
                Ok("acquired")
            }
        });
        assert_eq!(result, Ok("acquired"));
        assert_eq!(calls, 3);
    }

    #[test]
    fn retry_with_backoff_surfaces_error_when_exhausted() {
        let mut calls = 0usize;
        let result: Result<(), &str> = retry_with_backoff(4, Duration::ZERO, |_| {
            calls += 1;
            Err("still locked")
        });
        assert_eq!(result, Err("still locked"));
        assert_eq!(calls, 4);
    }
}
