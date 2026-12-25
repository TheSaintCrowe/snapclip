use crate::capture::{enable_dpi_awareness, CaptureRect};
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO,
};

struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    len: usize,
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap as *mut c_void);
        }
    }
}

impl Dib {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width as i32;
            info.bmiHeader.biHeight = -(height as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            ReleaseDC(std::ptr::null_mut(), screen);
            if dc.is_null() || bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(bitmap as *mut c_void);
                return Err("Windows refused to record the screen".to_string());
            }
            SelectObject(dc, bitmap as *mut c_void);
            Ok(Self { dc, bitmap, bits: bits as *mut u8, len: width as usize * height as usize * 4 })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.len)
        }
    }
}

struct LiveScreen {
    copy: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    readable: ID3D11Texture2D,
    area: D3D11_BOX,
}

impl LiveScreen {
    fn open(rect: &CaptureRect) -> Option<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            for a in 0.. {
                let adapter = factory.EnumAdapters1(a).ok()?;
                for o in 0.. {
                    let Ok(output) = adapter.EnumOutputs(o) else { break };
                    let desc = output.GetDesc().ok()?;
                    let d = desc.DesktopCoordinates;
                    let (right, bottom) = (rect.x + rect.width as i32, rect.y + rect.height as i32);
                    if rect.x < d.left || rect.y < d.top || right > d.right || bottom > d.bottom {
                        continue;
                    }
                    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
                        && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED
                    {
                        return None;
                    }
                    let left = (rect.x - d.left) as u32;
                    let top = (rect.y - d.top) as u32;
                    return Self::on(&adapter, &output, rect, (left, top)).ok();
                }
            }
            None
        }
    }

    unsafe fn on(
        adapter: &IDXGIAdapter1,
        output: &IDXGIOutput,
        rect: &CaptureRect,
        (left, top): (u32, u32),
    ) -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            &adapter.cast::<IDXGIAdapter>()?,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let none = windows::core::Error::empty;
        let (device, context) = (device.ok_or_else(none)?, context.ok_or_else(none)?);
        let copy = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
        let mut readable = None;
        device.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: rect.width,
                Height: rect.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            },
            None,
            Some(&mut readable),
        )?;
        Ok(Self {
            copy,
            context,
            readable: readable.ok_or_else(none)?,
            area: D3D11_BOX {
                left,
                top,
                front: 0,
                right: left + rect.width,
                bottom: top + rect.height,
                back: 1,
            },
        })
    }

    fn update(&mut self, to: &mut [u8], wait_ms: u32) -> windows::core::Result<bool> {
        unsafe {
            let (mut info, mut got) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.copy.AcquireNextFrame(wait_ms, &mut info, &mut got) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                other => other?,
            }
            let copied = match got {
                Some(screen) if info.LastPresentTime != 0 => screen.cast::<ID3D11Texture2D>().map(|from| {
                    self.context.CopySubresourceRegion(
                        &self.readable,
                        0,
                        0,
                        0,
                        0,
                        &from,
                        0,
                        Some(&self.area),
                    );
                    true
                }),
                _ => Ok(false),
            };
            let released = self.copy.ReleaseFrame();
            if !copied? {
                return Ok(false);
            }
            released?;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.readable, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let row = (self.area.right - self.area.left) as usize * 4;
            for (y, line) in to.chunks_exact_mut(row).enumerate() {
                let from = (map.pData as *const u8).add(y * map.RowPitch as usize);
                std::ptr::copy_nonoverlapping(from, line.as_mut_ptr(), row);
            }
            self.context.Unmap(&self.readable, 0);
            Ok(true)
        }
    }
}

pub struct Grabber {
    rect: CaptureRect,
    dib: Dib,
    live: Option<LiveScreen>,
    clean: Vec<u8>,
    pointer: Option<(i32, i32, isize)>,
    fresh: bool,
}

impl Grabber {
    pub fn new(rect: CaptureRect) -> Result<Self, String> {
        enable_dpi_awareness();
        let dib = Dib::new(rect.width, rect.height)?;
        let mut grabber = Self {
            live: LiveScreen::open(&rect),
            clean: vec![0; dib.len],
            rect,
            dib,
            pointer: None,
            fresh: false,
        };
        if let Some(live) = &mut grabber.live {
            let mut ready = false;
            for _ in 0..10 {
                match live.update(&mut grabber.clean, 60) {
                    Ok(true) => {
                        ready = true;
                        break;
                    }
                    Ok(false) => {}
                    Err(_) => break,
                }
            }
            grabber.fresh = ready;
            if !ready {
                grabber.live = None;
            }
        }
        Ok(grabber)
    }

    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    pub fn grab(&mut self) -> Result<Option<&[u8]>, String> {
        let pointer = pointer();
        if let Some(live) = &mut self.live {
            match live.update(&mut self.clean, 0) {
                Ok(new) => {
                    if !new && !self.fresh && pointer == self.pointer {
                        return Ok(None);
                    }
                    self.fresh = false;
                }
                Err(_) => {
                    self.live = LiveScreen::open(&self.rect);
                }
            }
            self.dib.pixels().copy_from_slice(&self.clean);
        }
        if self.live.is_none() {
            unsafe {
                let screen = GetDC(std::ptr::null_mut());
                let (w, h) = (self.rect.width as i32, self.rect.height as i32);
                let ok = BitBlt(self.dib.dc, 0, 0, w, h, screen, self.rect.x, self.rect.y, SRCCOPY);
                ReleaseDC(std::ptr::null_mut(), screen);
                if ok == 0 {
                    return Err("The screen can't be recorded right now".to_string());
                }
            }
        }
        self.pointer = pointer;
        unsafe { self.draw_pointer() };
        Ok(Some(self.dib.pixels()))
    }

    unsafe fn draw_pointer(&self) {
        let mut cursor: CURSORINFO = std::mem::zeroed();
        cursor.cbSize = size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut cursor) == 0 || cursor.flags & CURSOR_SHOWING == 0 {
            return;
        }
        let mut icon: ICONINFO = std::mem::zeroed();
        if GetIconInfo(cursor.hCursor, &mut icon) == 0 {
            return;
        }
        DeleteObject(icon.hbmMask as *mut c_void);
        DeleteObject(icon.hbmColor as *mut c_void);
        DrawIconEx(
            self.dib.dc,
            cursor.ptScreenPos.x - self.rect.x - icon.xHotspot as i32,
            cursor.ptScreenPos.y - self.rect.y - icon.yHotspot as i32,
            cursor.hCursor,
            0,
            0,
            0,
            std::ptr::null_mut(),
            DI_NORMAL,
        );
    }
}

fn pointer() -> Option<(i32, i32, isize)> {
    unsafe {
        let mut c: CURSORINFO = std::mem::zeroed();
        c.cbSize = size_of::<CURSORINFO>() as u32;
        (GetCursorInfo(&mut c) != 0 && c.flags & CURSOR_SHOWING != 0).then_some((
            c.ptScreenPos.x,
            c.ptScreenPos.y,
            c.hCursor as isize,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_give_the_same_picture() {
        let rect = CaptureRect { x: 40, y: 40, width: 200, height: 120 };
        let mut fast = Grabber::new(rect.clone()).unwrap();
        let mut slow = Grabber::new(rect).unwrap();
        slow.live = None;
        for _ in 0..20 {
            let a = fast.grab().unwrap().map(<[u8]>::to_vec);
            let b = slow.grab().unwrap().unwrap().to_vec();
            assert_eq!(b.len(), 200 * 120 * 4);
            let same = |a: &[u8]| {
                let off =
                    a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > 2));
                off.count() < 200
            };
            if a.is_none_or(|a| same(&a)) {
                return;
            }
        }
        panic!("the live copy shows something else than the screen");
    }
}
