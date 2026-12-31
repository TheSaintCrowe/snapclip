use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    Region,
    Window,
    Monitor,
}

#[allow(clippy::too_many_arguments)]
pub fn clamp_rect_to_bounds(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> Option<CaptureRect> {
    if vw <= 0 || vh <= 0 {
        return None;
    }
    let vr = vx.saturating_add(vw);
    let vb = vy.saturating_add(vh);
    let cl = left.clamp(vx, vr);
    let ct = top.clamp(vy, vb);
    let cr = right.clamp(vx, vr);
    let cb = bottom.clamp(vy, vb);
    if cr <= cl || cb <= ct {
        return None;
    }
    Some(CaptureRect { x: cl, y: ct, width: (cr - cl) as u32, height: (cb - ct) as u32 })
}

pub fn wait_delay(delay_secs: u8) {
    let clamped = delay_secs.min(10);
    if clamped > 0 {
        std::thread::sleep(Duration::from_secs(clamped as u64));
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, EnumDisplayMonitors,
        GetDC, GetDIBits, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, WS_EX_TOOLWINDOW,
    };

    const CAPTUREBLT: u32 = 0x4000_0000;

    pub fn enable_dpi_awareness() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    pub fn list_monitors() -> Vec<MonitorInfo> {
        enable_dpi_awareness();
        let mut monitors: Vec<MonitorInfo> = Vec::new();
        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: windows_sys::Win32::Graphics::Gdi::HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = &mut *(lparam as *mut Vec<MonitorInfo>);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut info) != 0 {
                let r = info.rcMonitor;
                let idx = list.len();
                list.push(MonitorInfo {
                    id: idx,
                    name: format!("Display {}", idx + 1),
                    x: r.left,
                    y: r.top,
                    width: (r.right - r.left).max(1) as u32,
                    height: (r.bottom - r.top).max(1) as u32,
                    is_primary: (info.dwFlags & 1) != 0,
                });
            }
            1
        }
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(enum_proc),
                (&mut monitors as *mut Vec<MonitorInfo>) as LPARAM,
            );
        }
        monitors
    }

    unsafe fn is_our_own(hwnd: HWND) -> bool {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == GetCurrentProcessId()
    }

    unsafe fn is_desktop_or_taskbar(hwnd: HWND) -> bool {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        matches!(
            String::from_utf16_lossy(&buf[..n]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }

    unsafe fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked = 0u32;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32) as *mut c_void,
            size_of::<u32>() as u32,
        );
        hr == 0 && cloaked != 0
    }

    const MIN_WINDOW_SIDE: i32 = 64;

    fn is_real_window(hwnd: HWND) -> bool {
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && !is_cloaked(hwnd)
                && !is_desktop_or_taskbar(hwnd)
                && GetWindowRect(hwnd, &mut r) != 0
                && r.right - r.left >= MIN_WINDOW_SIDE
                && r.bottom - r.top >= MIN_WINDOW_SIDE
        }
    }

    pub fn list_windows() -> Vec<WindowInfo> {
        enable_dpi_awareness();
        let mut windows: Vec<WindowInfo> = Vec::new();
        unsafe extern "system" fn enum_win(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_real_window(hwnd)
                || is_our_own(hwnd)
                || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0
            {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]);
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut r) != 0 {
                let list = &mut *(lparam as *mut Vec<WindowInfo>);
                list.push(WindowInfo {
                    hwnd: hwnd as isize,
                    title,
                    x: r.left,
                    y: r.top,
                    width: (r.right - r.left) as u32,
                    height: (r.bottom - r.top) as u32,
                });
            }
            1
        }
        unsafe {
            EnumWindows(Some(enum_win), (&mut windows as *mut Vec<WindowInfo>) as LPARAM);
        }
        windows
    }

    pub fn monitor_rect_at(x: i32, y: i32) -> Option<CaptureRect> {
        enable_dpi_awareness();
        unsafe {
            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut info) == 0 {
                return None;
            }
            let r = info.rcMonitor;
            Some(CaptureRect {
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(1) as u32,
                height: (r.bottom - r.top).max(1) as u32,
            })
        }
    }

    pub fn virtual_desktop_rect() -> CaptureRect {
        enable_dpi_awareness();
        unsafe {
            CaptureRect {
                x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32,
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32,
            }
        }
    }

    pub fn cursor_position() -> (i32, i32) {
        enable_dpi_awareness();
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn capture_rect_rgba(rect: CaptureRect) -> Result<RgbaImage, String> {
        enable_dpi_awareness();
        if rect.width == 0 || rect.height == 0 {
            return Err("Capture dimensions must be non-zero".to_string());
        }
        let w = rect.width as i32;
        let h = rect.height as i32;

        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return Err("Win32 GetDC failed".to_string());
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return Err("Win32 CreateCompatibleDC failed".to_string());
            }
            let hbm = CreateCompatibleBitmap(screen_dc, w, h);
            if hbm.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return Err("Win32 CreateCompatibleBitmap failed".to_string());
            }

            let old = SelectObject(mem_dc, hbm);
            let blt_ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, rect.x, rect.y, SRCCOPY | CAPTUREBLT);

            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let mut bgra = vec![0u8; (rect.width as usize) * (rect.height as usize) * 4];
            let scan_lines = if blt_ok != 0 {
                GetDIBits(
                    mem_dc,
                    hbm,
                    0,
                    rect.height,
                    bgra.as_mut_ptr() as *mut c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };

            SelectObject(mem_dc, old);
            DeleteObject(hbm);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);

            if blt_ok == 0 || scan_lines == 0 {
                return Err("Win32 BitBlt/GetDIBits failed".to_string());
            }

            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
                px[3] = 255;
            }
            RgbaImage::from_raw(rect.width, rect.height, bgra)
                .ok_or_else(|| "Failed to assemble RGBA image".to_string())
        }
    }

    pub fn capture_active_window(skip_snapclip: bool) -> Result<RgbaImage, String> {
        enable_dpi_awareness();
        unsafe {
            let front = GetForegroundWindow();
            let front_ok = !front.is_null() && is_real_window(front) && !(skip_snapclip && is_our_own(front));
            let hwnd = if front_ok {
                front
            } else {
                list_windows()
                    .first()
                    .map(|w| w.hwnd as HWND)
                    .ok_or_else(|| "There is no open window to capture".to_string())?
            };
            let mut r: RECT = std::mem::zeroed();
            let dwm_hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut r as *mut RECT) as *mut c_void,
                size_of::<RECT>() as u32,
            );
            if dwm_hr != 0 && GetWindowRect(hwnd, &mut r) == 0 {
                return Err("Failed to read foreground window bounds".to_string());
            }
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let clamped = clamp_rect_to_bounds(r.left, r.top, r.right, r.bottom, vx, vy, vw, vh)
                .ok_or_else(|| "Active window is outside visible desktop bounds".to_string())?;
            capture_rect_rgba(clamped)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn enable_dpi_awareness() {}

    pub fn list_monitors() -> Vec<MonitorInfo> {
        vec![MonitorInfo {
            id: 0,
            name: "Display 1 (Primary)".to_string(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            is_primary: true,
        }]
    }

    pub fn list_windows() -> Vec<WindowInfo> {
        vec![WindowInfo {
            hwnd: 1,
            title: "Workspace Editor".to_string(),
            x: 120,
            y: 80,
            width: 1280,
            height: 720,
        }]
    }

    pub fn capture_rect_rgba(rect: CaptureRect) -> Result<RgbaImage, String> {
        let w = rect.width.clamp(64, 3840);
        let h = rect.height.clamp(64, 2160);
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let grid = (x % 32 == 0) || (y % 32 == 0);
                let px = if y < 36 {
                    Rgba([18, 18, 21, 255])
                } else if grid {
                    Rgba([28, 28, 34, 255])
                } else {
                    Rgba([11, 11, 13, 255])
                };
                img.put_pixel(x, y, px);
            }
        }
        Ok(img)
    }

    pub fn monitor_rect_at(_x: i32, _y: i32) -> Option<CaptureRect> {
        Some(CaptureRect { x: 0, y: 0, width: 1280, height: 720 })
    }

    pub fn virtual_desktop_rect() -> CaptureRect {
        CaptureRect { x: 0, y: 0, width: 1280, height: 720 }
    }

    pub fn cursor_position() -> (i32, i32) {
        (0, 0)
    }

    pub fn capture_active_window(_skip_snapclip: bool) -> Result<RgbaImage, String> {
        capture_rect_rgba(CaptureRect { x: 0, y: 0, width: 1024, height: 640 })
    }
}

pub use platform::{
    capture_active_window, capture_rect_rgba, cursor_position, enable_dpi_awareness, list_monitors,
    list_windows, monitor_rect_at, virtual_desktop_rect,
};

pub fn capture_active_monitor() -> Result<RgbaImage, String> {
    let (x, y) = cursor_position();
    let rect = monitor_rect_at(x, y).ok_or_else(|| "Could not find the screen".to_string())?;
    capture_rect_rgba(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_rect_returns_expected_dimensions() {
        let img = capture_rect_rgba(CaptureRect { x: 0, y: 0, width: 320, height: 180 }).unwrap();
        assert_eq!(img.width(), 320);
        assert_eq!(img.height(), 180);
    }

    #[test]
    fn active_monitor_is_exactly_one_of_the_screens() {
        let (x, y) = cursor_position();
        let r = monitor_rect_at(x, y).unwrap();
        assert!(list_monitors()
            .iter()
            .any(|m| (m.x, m.y, m.width, m.height) == (r.x, r.y, r.width, r.height)));
    }

    #[test]
    fn clamp_rect_to_bounds_clamps_window_to_virtual_desktop() {
        let r = clamp_rect_to_bounds(-20, 40, 800, 1200, 0, 0, 1920, 1080).unwrap();
        assert_eq!(r.x, 0);
        assert_eq!(r.y, 40);
        assert_eq!(r.width, 800);
        assert_eq!(r.height, 1040);

        assert!(clamp_rect_to_bounds(2000, 0, 2400, 500, 0, 0, 1920, 1080).is_none());
    }
}
