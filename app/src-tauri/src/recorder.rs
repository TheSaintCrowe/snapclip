use crate::audio::Mixer;
use crate::capture::CaptureRect;
use crate::screen_grab::Grabber;
use crate::video::{VideoWriter, SAMPLE_RATE, TICKS_PER_SECOND};
use crate::yuv::bgra_to_nv12;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::Duration;

pub const MIN_SIZE: u32 = 32;
const MAX_SIDE: u32 = 4096;
const MAX_HOURS: i64 = 3;
const KEEP_FREE_BYTES: u64 = 400_000_000;
const MAX_WAITING: u32 = 8;

fn now() -> i64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut count, mut per_second) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut per_second);
    }
    (count as i128 * TICKS_PER_SECOND as i128 / per_second.max(1) as i128) as i64
}

#[derive(Default, Clone)]
struct Clock {
    pieces: Vec<(i64, Option<i64>)>,
}

impl Clock {
    fn started(&self) -> bool {
        !self.pieces.is_empty()
    }

    fn running(&self) -> bool {
        self.pieces.last().is_some_and(|p| p.1.is_none())
    }

    fn go(&mut self, at: i64) {
        if !self.running() {
            self.pieces.push((at, None));
        }
    }

    fn hold(&mut self, at: i64) {
        if let Some((begin, end @ None)) = self.pieces.last_mut() {
            *end = Some(at.max(*begin));
        }
    }

    fn time(&self, at: i64) -> i64 {
        let part = |&(begin, end): &(i64, Option<i64>)| (end.map_or(at, |e| e.min(at)) - begin).max(0);
        self.pieces.iter().map(part).sum()
    }

    fn place(&self, at: i64) -> Option<i64> {
        let inside = |&(begin, end): &(i64, Option<i64>)| at >= begin && end.is_none_or(|e| at < e);
        self.pieces.iter().any(inside).then(|| self.time(at))
    }
}

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    discard: AtomicBool,
    closed: AtomicBool,
    saving: AtomicBool,
    start: AtomicBool,
    sound: AtomicBool,
    mic: AtomicBool,
    mic_missing: AtomicBool,
    loudness: AtomicU32,
    clock: Mutex<Clock>,
}

fn is(flag: &AtomicBool) -> bool {
    flag.load(Ordering::SeqCst)
}

fn set(flag: &AtomicBool, value: bool) {
    flag.store(value, Ordering::SeqCst);
}

impl Control {
    fn clock(&self) -> MutexGuard<'_, Clock> {
        self.clock.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ended(&self) -> bool {
        is(&self.stop) || is(&self.discard)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarState {
    pub ms: i64,
    pub started: bool,
    pub paused: bool,
    pub saving: bool,
    pub sound: bool,
    pub mic: bool,
    pub mic_missing: bool,
    pub loudness: u32,
}

static ACTIVE: Mutex<Option<Arc<Control>>> = Mutex::new(None);

fn active() -> MutexGuard<'static, Option<Arc<Control>>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn bar_state() -> Option<BarState> {
    let c = active().clone()?;
    let clock = c.clock().clone();
    let ticks = clock.time(now());
    Some(BarState {
        ms: ticks / 10_000,
        started: clock.started(),
        paused: clock.started() && !clock.running(),
        saving: is(&c.saving),
        sound: is(&c.sound),
        mic: is(&c.mic),
        mic_missing: is(&c.mic_missing),
        loudness: c.loudness.load(Ordering::SeqCst),
    })
}

pub fn bar_action(action: &str) {
    let Some(c) = active().clone() else { return };
    let flip = |flag: &AtomicBool| {
        flag.fetch_xor(true, Ordering::SeqCst);
    };
    match action {
        "start" => set(&c.start, true),
        "stop" if c.clock().time(now()) < TICKS_PER_SECOND / 2 && !is(&c.discard) => {}
        "stop" => set(&c.stop, true),
        "discard" => set(&c.discard, true),
        "sound" => flip(&c.sound),
        "mic" => flip(&c.mic),
        "pause" if !is(&c.saving) && !c.ended() => {
            let mut clock = c.clock();
            if clock.running() {
                clock.hold(now());
            } else if clock.started() {
                clock.go(now());
            }
        }
        _ => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Running {
    Nothing,
    MovedOn,
    Saving,
}

pub fn press_main_button() -> Running {
    match active().as_ref() {
        None => Running::Nothing,
        Some(c) if is(&c.saving) => Running::Saving,
        Some(c) => {
            set(if is(&c.start) { &c.stop } else { &c.start }, true);
            Running::MovedOn
        }
    }
}

pub fn finish_before_quitting() {
    if let Some(c) = active().as_ref() {
        set(&c.stop, true);
    }
    for _ in 0..100 {
        if active().is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub sound: bool,
    pub mic: bool,
}

pub struct Recorded {
    pub width: u32,
    pub height: u32,
    pub sound: bool,
    pub mic: bool,
    pub ended_because: Option<&'static str>,
}

pub struct Session(Arc<Control>);

impl Drop for Session {
    fn drop(&mut self) {
        set(&self.0.closed, true);
        *active() = None;
    }
}

enum ToWrite {
    Picture { nv12: Arc<Vec<u8>>, at: i64 },
    Sound { samples: Vec<i16>, first: u64 },
}

impl Session {
    pub fn begin(options: Options) -> Self {
        let control = Arc::new(Control::default());
        set(&control.sound, options.sound);
        set(&control.mic, options.mic);
        *active() = Some(control.clone());
        Self(control)
    }

    pub fn record(&self, rect: CaptureRect, fps: u32, file: &Path) -> Result<Option<Recorded>, String> {
        let c = &self.0;
        let rect = CaptureRect { width: rect.width & !1, height: rect.height & !1, ..rect };
        if rect.width > MAX_SIDE || rect.height > MAX_SIDE {
            return Err(format!("That area is too big. Up to {MAX_SIDE} pixels a side work"));
        }
        let mut grabber = Grabber::new(rect.clone())?;
        frame::show(rect.clone(), c.clone());
        let (send, receive) = mpsc::channel::<ToWrite>();
        let waiting = Arc::new(AtomicU32::new(0));
        let (ready_tx, ready_rx) = mpsc::channel();
        let writer = {
            let (file, waiting) = (file.to_path_buf(), waiting.clone());
            let (w, h) = (rect.width, rect.height);
            std::thread::spawn(move || -> Result<(), String> {
                let mut video = VideoWriter::create(&file, w, h, fps)?;
                let _ = ready_tx.send(());
                for part in receive {
                    match part {
                        ToWrite::Picture { nv12, at } => {
                            waiting.fetch_sub(1, Ordering::SeqCst);
                            video.picture(&nv12, at)?;
                        }
                        ToWrite::Sound { samples, first } => video.sound(&samples, first)?,
                    }
                }
                video.finish()
            })
        };
        let joined = |w: std::thread::JoinHandle<Result<(), String>>| {
            w.join().unwrap_or_else(|_| Err("Writing the video stopped unexpectedly".to_string()))
        };
        if ready_rx.recv().is_err() {
            joined(writer)?;
            return Err("The video could not be started".to_string());
        }

        let listener = {
            let (c, send) = (c.clone(), send.clone());
            std::thread::spawn(move || listen(&c, &send))
        };

        while !is(&c.start) && !c.ended() {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !is(&c.start) {
            set(&c.discard, true);
        } else {
            c.clock().go(now());
        }
        let outcome = self.take_pictures(&mut grabber, &rect, fps, file, &send, &waiting, &writer);
        c.clock().hold(now());
        set(&c.saving, true);
        set(&c.stop, true);
        let _ = listener.join();
        drop(send);
        let written = joined(writer);
        if is(&c.discard) {
            return Ok(None);
        }
        written?;
        let ended_because = outcome?;
        Ok(Some(Recorded {
            width: rect.width,
            height: rect.height,
            sound: is(&c.sound),
            mic: is(&c.mic),
            ended_because,
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn take_pictures(
        &self,
        grabber: &mut Grabber,
        rect: &CaptureRect,
        fps: u32,
        file: &Path,
        send: &mpsc::Sender<ToWrite>,
        waiting: &AtomicU32,
        writer: &std::thread::JoinHandle<Result<(), String>>,
    ) -> Result<Option<&'static str>, String> {
        let c = &self.0;
        let step = TICKS_PER_SECOND / fps as i64;
        let mut last: Option<Arc<Vec<u8>>> = None;
        let mut next = 0i64;
        let mut disk_checked = -1;
        while !c.ended() && !writer.is_finished() {
            let time = {
                let place = c.clock().place(now());
                match place {
                    Some(t) => t,
                    None => {
                        std::thread::sleep(Duration::from_millis(15));
                        continue;
                    }
                }
            };
            if time < next * step {
                let wait = Duration::from_nanos((next * step - time) as u64 * 100);
                std::thread::sleep(wait.min(Duration::from_millis(40)));
                continue;
            }
            let number = time / step;
            let second = time / TICKS_PER_SECOND;
            if second != disk_checked {
                disk_checked = second;
                if second >= MAX_HOURS * 3600 {
                    return Ok(Some("It reached 3 hours"));
                }
                if free_space(file).is_some_and(|free| free < KEEP_FREE_BYTES) {
                    return Ok(Some("The disk is almost full"));
                }
            }
            match grabber.grab() {
                Ok(Some(bgra)) => {
                    let mut nv12 = last.take().and_then(Arc::into_inner).unwrap_or_default();
                    bgra_to_nv12(bgra, rect.width as usize, rect.height as usize, &mut nv12);
                    last = Some(Arc::new(nv12));
                }
                Ok(None) => {}
                Err(e) if last.is_none() => return Err(e),
                Err(_) => {}
            }
            if let Some(nv12) = &last {
                if waiting.load(Ordering::SeqCst) < MAX_WAITING {
                    waiting.fetch_add(1, Ordering::SeqCst);
                    let _ = send.send(ToWrite::Picture { nv12: nv12.clone(), at: number * step });
                }
            }
            next = number + 1;
        }
        Ok(None)
    }
}

fn listen(c: &Control, send: &mpsc::Sender<ToWrite>) {
    const LATE: i64 = TICKS_PER_SECOND / 5;
    let samples = |ticks: i64| (ticks.max(0) as u64) * SAMPLE_RATE as u64 / TICKS_PER_SECOND as u64;
    let mut mixer = Mixer::new();
    loop {
        let ended = c.ended();
        if ended {
            std::thread::sleep(Duration::from_nanos(LATE as u64 * 100));
        }
        let clock = c.clock().clone();
        let until = clock.time(if ended { now() } else { now() - LATE });
        let on = (is(&c.sound), is(&c.mic));
        let (first, sound) = mixer.collect(on, samples(until), |at| clock.place(at).map(samples));
        c.loudness.store(mixer.loudness, Ordering::SeqCst);
        set(&c.mic_missing, mixer.mic_missing);
        if !sound.is_empty() && send.send(ToWrite::Sound { samples: sound, first }).is_err() {
            return;
        }
        if ended {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn free_space(file: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let folder: Vec<u16> = file.parent()?.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

pub fn place_bar(area: &CaptureRect, bar: (i32, i32), screen: (i32, i32, i32, i32)) -> (i32, i32) {
    const GAP: i32 = 10;
    let x = area.x + (area.width as i32 - bar.0) / 2;
    let bottom = area.y + area.height as i32;
    let y = if bottom + GAP + bar.1 <= screen.3 {
        bottom + GAP
    } else if area.y - GAP - bar.1 >= screen.1 {
        area.y - GAP - bar.1
    } else {
        bottom.min(screen.3) - GAP - bar.1
    };
    (x.clamp(screen.0, (screen.2 - bar.0).max(screen.0)), y.clamp(screen.1, (screen.3 - bar.1).max(screen.1)))
}

mod frame {
    use super::{is, Control};
    use crate::capture::{enable_dpi_awareness, CaptureRect};
    use std::ffi::c_void;
    use std::sync::Arc;
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, SetWindowRgn, RGN_DIFF,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
        SetLayeredWindowAttributes, SetWindowDisplayAffinity, ShowWindow, LWA_ALPHA, MSG, PM_REMOVE,
        SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const LINE: i32 = 2;

    pub fn show(area: CaptureRect, control: Arc<Control>) {
        std::thread::spawn(move || {
            enable_dpi_awareness();
            unsafe { run(area, &control) }
        });
    }

    unsafe fn run(area: CaptureRect, control: &Control) {
        let class: Vec<u16> = "SnapClipRecordingFrame\0".encode_utf16().collect();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.hInstance = GetModuleHandleW(std::ptr::null());
        wc.lpfnWndProc = Some(DefWindowProcW);
        wc.lpszClassName = class.as_ptr();
        wc.hbrBackground = CreateSolidBrush(0x0044_44EF);
        if RegisterClassW(&wc) == 0 {
            DeleteObject(wc.hbrBackground as *mut c_void);
        }
        let (w, h) = (area.width as i32 + 2 * LINE, area.height as i32 + 2 * LINE);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            area.x - LINE,
            area.y - LINE,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            wc.hInstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let outline = CreateRectRgn(0, 0, w, h);
        let hole = CreateRectRgn(LINE, LINE, w - LINE, h - LINE);
        CombineRgn(outline, outline, hole, RGN_DIFF);
        DeleteObject(hole as *mut c_void);
        SetWindowRgn(hwnd, outline, 0);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let mut msg: MSG = std::mem::zeroed();
        while !is(&control.closed) && !is(&control.saving) {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::VideoReader;

    fn area(x: i32, y: i32, width: u32, height: u32) -> CaptureRect {
        CaptureRect { x, y, width, height }
    }

    #[test]
    fn bar_never_leaves_the_screen_and_avoids_the_area_when_it_can() {
        let (bar, screen) = ((250, 36), (0, 0, 1920, 1080));
        assert_eq!(place_bar(&area(100, 100, 450, 300), bar, screen), (200, 410));
        assert_eq!(place_bar(&area(100, 500, 450, 570), bar, screen), (200, 454));
        assert_eq!(place_bar(&area(0, 0, 1920, 1080), bar, screen), (835, 1034));
        assert_eq!(place_bar(&area(1900, 10, 20, 20), bar, screen), (1670, 40));
        assert_eq!(place_bar(&area(-1900, 0, 20, 20), bar, (-1920, 0, 0, 1080)), (-1920, 30));
    }

    #[test]
    fn a_pause_is_cut_out_of_the_time() {
        let mut c = Clock::default();
        assert_eq!((c.time(500), c.place(500), c.started()), (0, None, false));
        c.go(1000);
        c.go(1500);
        assert_eq!((c.time(1600), c.place(1600), c.place(900)), (600, Some(600), None));
        c.hold(2000);
        c.hold(2500);
        assert_eq!((c.time(9000), c.place(9000), c.running()), (1000, None, false));
        c.go(5000);
        assert_eq!((c.time(5200), c.place(5200), c.place(4990)), (1200, Some(1200), None));
        assert_eq!((c.place(1950), c.time(1950)), (Some(950), 950));
    }

    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn nothing_is_recorded_before_start() {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let session = Session::begin(Options { sound: false, mic: false });
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(900));
            assert!(!bar_state().unwrap().started);
            bar_action("discard");
        });
        let out = session.record(area(10, 10, 200, 100), 30, &dir.path().join("a.mp4")).unwrap();
        assert!(out.is_none());
    }

    #[test]
    fn records_pauses_and_stops() {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        let session = Session::begin(Options { sound: true, mic: false });
        std::thread::spawn(|| {
            let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
            wait(600);
            assert_eq!(press_main_button(), Running::MovedOn);
            while !bar_state().unwrap().started {
                wait(5);
            }
            wait(1000);
            bar_action("pause");
            wait(700);
            assert!(bar_state().unwrap().paused);
            bar_action("pause");
            wait(1000);
            assert_eq!(press_main_button(), Running::MovedOn);
        });
        let done = session.record(area(10, 10, 301, 201), 30, &file).unwrap().unwrap();
        assert_eq!((done.width, done.height, done.sound, done.mic), (300, 200, true, false));
        drop(session);
        assert_eq!(press_main_button(), Running::Nothing);
        let mut r = VideoReader::open(&file).unwrap();
        assert!((1850..2300).contains(&r.duration_ms), "{}", r.duration_ms);
        let mut n = 0;
        while r.next(|_| false).unwrap().is_some() {
            n += 1;
        }
        assert!((50..=68).contains(&n), "{n} pictures");
    }
}
