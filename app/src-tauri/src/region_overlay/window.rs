use super::{
    compute_loupe_position, compute_pill_position, dim_rgb_55, normalize_region_rect, OverlayKind,
    OverlayPick,
};
use crate::capture::{cursor_position, enable_dpi_awareness, monitor_rect_at};
use crate::eyedropper::ColorFormat;
use image::RgbaImage;
use std::ffi::{c_void, OsStr};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetPixel, GetStockObject,
    InvalidateRect, Rectangle, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HBITMAP, HDC, HFONT,
    NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetWindowLongPtrW,
    LoadCursorW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    ShowWindow, TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_CROSS, MSG,
    SW_SHOW, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

static CLASS_COUNTER: AtomicU64 = AtomicU64::new(1);

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[inline]
fn get_x_lparam(lp: LPARAM) -> i32 {
    (lp as u32 & 0xFFFF) as i16 as i32
}

#[inline]
fn get_y_lparam(lp: LPARAM) -> i32 {
    ((lp as u32 >> 16) & 0xFFFF) as i16 as i32
}

struct OverlayState {
    width: i32,
    height: i32,
    bright_dc: HDC,
    bright_bm: HBITMAP,
    dim_dc: HDC,
    dim_bm: HBITMAP,
    back_dc: HDC,
    back_bm: HBITMAP,
    font: HFONT,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    origin: (i32, i32),
    kind: OverlayKind,
    format: ColorFormat,
    hint: String,
    hint_center_x: i32,
    hint_y: i32,
    result: Option<OverlayPick>,
}

unsafe fn draw_pill(st: &OverlayState, x: i32, y: i32, w: i32, h: i32, text: &str) {
    let rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
    let fill_brush = CreateSolidBrush(0x0015_1212);
    FillRect(st.back_dc, &rect, fill_brush);
    DeleteObject(fill_brush as *mut c_void);
    draw_frame(st.back_dc, x, y, w, h, 0x002F_2828);

    let old_font = if !st.font.is_null() {
        SelectObject(st.back_dc, st.font as *mut c_void)
    } else {
        std::ptr::null_mut()
    };
    SetBkMode(st.back_dc, TRANSPARENT as i32);
    SetTextColor(st.back_dc, 0x00F5_F3F2);
    let wide = to_wide(text);
    let mut text_rect = rect;
    DrawTextW(
        st.back_dc,
        wide.as_ptr(),
        (wide.len().saturating_sub(1)) as i32,
        &mut text_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    if !old_font.is_null() {
        SelectObject(st.back_dc, old_font);
    }
}

unsafe fn draw_frame(dc: HDC, x: i32, y: i32, w: i32, h: i32, color: u32) {
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_pen = SelectObject(dc, pen as *mut c_void);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    Rectangle(dc, x, y, x + w, y + h);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(pen as *mut c_void);
}

fn pill_width(text: &str) -> i32 {
    text.chars().count() as i32 * 8 + 18
}

unsafe fn draw_loupe(st: &OverlayState) {
    const CELLS: i32 = 11;
    const CELL: i32 = 14;
    const SIZE: i32 = CELLS * CELL;
    const LABEL_H: i32 = 28;

    let (ox, oy) = st.origin;
    let bounds = monitor_rect_at(st.cur_x + ox, st.cur_y + oy)
        .map(|m| {
            let (l, t) = (m.x - ox, m.y - oy);
            (l, t, l + m.width as i32, t + m.height as i32)
        })
        .map(|(l, t, r, b)| (l.max(0), t.max(0), r.min(st.width), b.min(st.height)))
        .unwrap_or((0, 0, st.width, st.height));

    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < st.width && y < st.height;
    let center = GetPixel(st.bright_dc, st.cur_x, st.cur_y);
    let (r, g, b) = (center as u8, (center >> 8) as u8, (center >> 16) as u8);
    let label = st.format.write(r, g, b);
    let width = SIZE.max(pill_width(&label));
    let (x, y) = compute_loupe_position((st.cur_x, st.cur_y), (width, SIZE + LABEL_H), bounds);
    let grid_x = x + (width - SIZE) / 2;

    let back = CreateSolidBrush(0x0015_1212);
    let whole = RECT { left: x, top: y, right: x + width, bottom: y + SIZE };
    FillRect(st.back_dc, &whole, back);
    DeleteObject(back as *mut c_void);
    for row in 0..CELLS {
        for col in 0..CELLS {
            let (px, py) = (st.cur_x + col - CELLS / 2, st.cur_y + row - CELLS / 2);
            let color = if inside(px, py) { GetPixel(st.bright_dc, px, py) } else { 0 };
            let brush = CreateSolidBrush(color);
            let cell = RECT {
                left: grid_x + col * CELL,
                top: y + row * CELL,
                right: grid_x + (col + 1) * CELL,
                bottom: y + (row + 1) * CELL,
            };
            FillRect(st.back_dc, &cell, brush);
            DeleteObject(brush as *mut c_void);
        }
    }
    let mid = CELLS / 2 * CELL;
    draw_frame(st.back_dc, grid_x + mid - 1, y + mid - 1, CELL + 2, CELL + 2, 0x0000_0000);
    draw_frame(st.back_dc, grid_x + mid, y + mid, CELL, CELL, 0x00FF_FFFF);
    draw_frame(st.back_dc, x, y, width, SIZE, 0x00F0_E8E2);
    draw_pill(st, x, y + SIZE, width, LABEL_H, &label);
}

impl Drop for OverlayState {
    fn drop(&mut self) {
        unsafe {
            if !self.bright_dc.is_null() {
                DeleteDC(self.bright_dc);
            }
            if !self.bright_bm.is_null() {
                DeleteObject(self.bright_bm as *mut c_void);
            }
            if !self.dim_dc.is_null() {
                DeleteDC(self.dim_dc);
            }
            if !self.dim_bm.is_null() {
                DeleteObject(self.dim_bm as *mut c_void);
            }
            if !self.back_dc.is_null() {
                DeleteDC(self.back_dc);
            }
            if !self.back_bm.is_null() {
                DeleteObject(self.back_bm as *mut c_void);
            }
            if !self.font.is_null() {
                DeleteObject(self.font as *mut c_void);
            }
        }
    }
}

unsafe fn create_dib_from_rgba(
    screen_dc: HDC,
    img: &RgbaImage,
    dimmed: bool,
) -> Result<(HDC, HBITMAP), String> {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let dc = CreateCompatibleDC(screen_dc);
    if dc.is_null() {
        return Err("CreateCompatibleDC failed".to_string());
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [std::mem::zeroed()],
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let hbm = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if hbm.is_null() || bits.is_null() {
        DeleteDC(dc);
        return Err("CreateDIBSection failed".to_string());
    }

    let raw = img.as_raw();
    let dst = std::slice::from_raw_parts_mut(bits as *mut u8, raw.len());
    if dimmed {
        for (src_px, dst_px) in raw.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            dst_px[0] = dim_rgb_55(src_px[2]);
            dst_px[1] = dim_rgb_55(src_px[1]);
            dst_px[2] = dim_rgb_55(src_px[0]);
            dst_px[3] = 255;
        }
    } else {
        for (src_px, dst_px) in raw.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            dst_px[0] = src_px[2];
            dst_px[1] = src_px[1];
            dst_px[2] = src_px[0];
            dst_px[3] = 255;
        }
    }

    SelectObject(dc, hbm as *mut c_void);
    Ok((dc, hbm))
}

unsafe fn cancel(hwnd: HWND, state_ptr: *mut OverlayState) {
    if !state_ptr.is_null() {
        (*state_ptr).dragging = false;
        (*state_ptr).result = None;
    }
    ReleaseCapture();
    DestroyWindow(hwnd);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !state_ptr.is_null() && !hdc.is_null() {
                let st = &*state_ptr;
                BitBlt(st.back_dc, 0, 0, st.width, st.height, st.dim_dc, 0, 0, SRCCOPY);

                if st.dragging && st.kind == OverlayKind::Region {
                    let sx = st.start_x.min(st.cur_x).clamp(0, st.width);
                    let sy = st.start_y.min(st.cur_y).clamp(0, st.height);
                    let ex = st.start_x.max(st.cur_x).clamp(0, st.width);
                    let ey = st.start_y.max(st.cur_y).clamp(0, st.height);
                    let sw = ex - sx;
                    let sh = ey - sy;

                    if sw >= 1 && sh >= 1 {
                        BitBlt(st.back_dc, sx, sy, sw, sh, st.bright_dc, sx, sy, SRCCOPY);

                        draw_frame(st.back_dc, sx, sy, sw, sh, 0x00F0_E8E2);
                        let label = format!("{} \u{00D7} {}", sw, sh);
                        let pill_w = pill_width(&label).max(76);
                        let pill_h = 24;
                        let (px, py) = compute_pill_position(sx, sy, pill_w, pill_h, st.width, st.height);
                        draw_pill(st, px, py, pill_w, pill_h, &label);
                    }
                }
                if !st.hint.is_empty() && (!st.dragging || st.kind == OverlayKind::Color) {
                    let w = pill_width(&st.hint);
                    draw_pill(st, st.hint_center_x - w / 2, st.hint_y, w, 28, &st.hint);
                }
                if st.kind == OverlayKind::Color {
                    draw_loupe(st);
                }

                BitBlt(hdc, 0, 0, st.width, st.height, st.back_dc, 0, 0, SRCCOPY);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                let x = get_x_lparam(lparam);
                let y = get_y_lparam(lparam);
                st.dragging = true;
                st.start_x = x;
                st.start_y = y;
                st.cur_x = x;
                st.cur_y = y;
                SetCapture(hwnd);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                if st.dragging || st.kind == OverlayKind::Color {
                    st.cur_x = get_x_lparam(lparam);
                    st.cur_y = get_y_lparam(lparam);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                if st.dragging {
                    st.dragging = false;
                    st.cur_x = get_x_lparam(lparam);
                    st.cur_y = get_y_lparam(lparam);
                    ReleaseCapture();
                    let (max_x, max_y) = (st.width - 1, st.height - 1);
                    st.result = match st.kind {
                        OverlayKind::Color => Some(OverlayPick::Color {
                            x: st.cur_x.clamp(0, max_x) as u32,
                            y: st.cur_y.clamp(0, max_y) as u32,
                            format: st.format,
                        }),
                        OverlayKind::Region => normalize_region_rect(
                            st.start_x,
                            st.start_y,
                            st.cur_x,
                            st.cur_y,
                            0,
                            0,
                            st.width.max(0) as u32,
                            st.height.max(0) as u32,
                        )
                        .map(OverlayPick::Region)
                        .or(Some(OverlayPick::Click {
                            x: st.cur_x.clamp(0, max_x) as u32,
                            y: st.cur_y.clamp(0, max_y) as u32,
                        })),
                    };
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_RBUTTONUP => {
            cancel(hwnd, state_ptr);
            0
        }
        WM_KEYDOWN => {
            if wparam as u16 == VK_ESCAPE {
                cancel(hwnd, state_ptr);
            } else if wparam as u16 == VK_TAB && !state_ptr.is_null() {
                let st = &mut *state_ptr;
                st.format = st.format.next();
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_TIMER => {
            if GetAsyncKeyState(VK_ESCAPE as i32) as u16 & 0x8000 != 0 {
                cancel(hwnd, state_ptr);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_overlay(
    frozen: Arc<RgbaImage>,
    origin: (i32, i32),
    kind: OverlayKind,
    hint: &str,
) -> Result<Option<OverlayPick>, String> {
    let hint = hint.to_string();
    let (vx, vy) = origin;
    let (vw, vh) = (frozen.width() as i32, frozen.height() as i32);
    std::thread::spawn(move || -> Result<Option<OverlayPick>, String> {
        enable_dpi_awareness();
        let mouse = cursor_position();
        let hint_at = monitor_rect_at(mouse.0, mouse.1)
            .map(|m| (m.x - vx + m.width as i32 / 2, m.y - vy + 28))
            .unwrap_or((vw / 2, 28));
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return Err("Win32 GetDC failed for region overlay".to_string());
            }

            let (bright_dc, bright_bm) =
                create_dib_from_rgba(screen_dc, &frozen, false).inspect_err(|_| {
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                })?;
            let (dim_dc, dim_bm) = create_dib_from_rgba(screen_dc, &frozen, kind == OverlayKind::Region)
                .inspect_err(|_| {
                    DeleteDC(bright_dc);
                    DeleteObject(bright_bm as *mut c_void);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                })?;

            let back_dc = CreateCompatibleDC(screen_dc);
            let back_bm = CreateCompatibleBitmap(screen_dc, vw, vh);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            if back_dc.is_null() || back_bm.is_null() {
                if !back_dc.is_null() {
                    DeleteDC(back_dc);
                }
                if !back_bm.is_null() {
                    DeleteObject(back_bm as *mut c_void);
                }
                DeleteDC(bright_dc);
                DeleteObject(bright_bm as *mut c_void);
                DeleteDC(dim_dc);
                DeleteObject(dim_bm as *mut c_void);
                return Err("Failed to allocate overlay backbuffer".to_string());
            }
            SelectObject(back_dc, back_bm as *mut c_void);

            let font_name = to_wide("Consolas");
            let font = CreateFontW(-13, 0, 0, 0, 600, 0, 0, 0, 0, 0, 0, 0, 0, font_name.as_ptr());

            let mut state = Box::new(OverlayState {
                width: vw,
                height: vh,
                bright_dc,
                bright_bm,
                dim_dc,
                dim_bm,
                back_dc,
                back_bm,
                font,
                dragging: false,
                start_x: 0,
                start_y: 0,
                cur_x: (mouse.0 - vx).clamp(0, vw - 1),
                cur_y: (mouse.1 - vy).clamp(0, vh - 1),
                origin,
                kind,
                format: ColorFormat::Hex,
                hint,
                hint_center_x: hint_at.0,
                hint_y: hint_at.1,
                result: None,
            });

            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_id = CLASS_COUNTER.fetch_add(1, Ordering::SeqCst);
            let class_name = to_wide(&format!("SnapClipRegionOverlay_{}", class_id));
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_CROSS),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 {
                return Err("Win32 RegisterClassW failed for region overlay".to_string());
            }

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_POPUP | WS_VISIBLE,
                vx,
                vy,
                vw,
                vh,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                UnregisterClassW(class_name.as_ptr(), hinstance);
                return Err("Win32 CreateWindowExW failed for region overlay".to_string());
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *state as *mut OverlayState) as isize);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            SetTimer(hwnd, 1, 60, None);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            UnregisterClassW(class_name.as_ptr(), hinstance);
            Ok(state.result)
        }
    })
    .join()
    .map_err(|_| "Region overlay thread panicked".to_string())?
}
