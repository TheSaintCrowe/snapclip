use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnippingToolStatus {
    pub enabled: bool,
    pub active: bool,
    pub supported: bool,
    pub method: String,
}

pub fn format_startup_command(exe_path: &str, minimized_to_tray: bool) -> String {
    if minimized_to_tray {
        format!("\"{}\" --tray", exe_path)
    } else {
        format!("\"{}\"", exe_path)
    }
}

pub fn add_disabled_hotkey_char(existing: &str, ch: char) -> String {
    let upper = ch.to_ascii_uppercase();
    if existing.chars().any(|c| c.to_ascii_uppercase() == upper) {
        return existing.to_string();
    }
    let mut out = String::with_capacity(existing.len() + 1);
    out.push_str(existing);
    out.push(upper);
    out
}

pub fn remove_disabled_hotkey_char(existing: &str, ch: char) -> String {
    let upper = ch.to_ascii_uppercase();
    existing.chars().filter(|c| c.to_ascii_uppercase() != upper).collect()
}

pub fn get_snipping_tool_status(enabled: bool) -> SnippingToolStatus {
    #[cfg(windows)]
    {
        SnippingToolStatus {
            enabled,
            active: win_impl::hook_running(),
            supported: true,
            method: "WH_KEYBOARD_LL".to_string(),
        }
    }
    #[cfg(not(windows))]
    {
        SnippingToolStatus {
            enabled,
            active: win_impl::hook_running(),
            supported: false,
            method: "simulated".to_string(),
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use super::format_startup_command;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::thread::JoinHandle;
    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, LPARAM, LRESULT, WPARAM,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, GetCurrentThreadId, OpenEventW, SetEvent, WaitForSingleObject,
        EVENT_MODIFY_STATE, INFINITE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LSHIFT, VK_LWIN, VK_RSHIFT, VK_RWIN, VK_S,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, FindWindowW, GetMessageW, GetWindowLongPtrW, PeekMessageW,
        PostThreadMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowsHookExW, ShowWindow,
        TranslateMessage, UnhookWindowsHookEx, GWL_EXSTYLE, HHOOK, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
        SW_RESTORE, SW_SHOW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };

    struct Hook {
        thread_id: u32,
        thread: JoinHandle<()>,
    }

    static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
    static S_HELD: AtomicBool = AtomicBool::new(false);
    static APP_HANDLE: Mutex<Option<AppHandle>> = Mutex::new(None);

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn instance_name(kind: &str) -> Vec<u16> {
        let suffix = match crate::paths::separate_profile() {
            Some(dir) => format!("_{}", dir.to_string_lossy().replace(['\\', '/', ':'], "-")),
            None => String::new(),
        };
        to_wide(&format!("Local\\SnapClip_SingleInstance_{}{}", kind, suffix))
    }

    pub fn listen_for_quit(on_quit: impl FnOnce() + Send + 'static) {
        let suffix = match crate::paths::separate_profile() {
            Some(dir) => format!("-{}", dir.to_string_lossy().replace(['\\', '/', ':'], "-")),
            None => String::new(),
        };
        let name = to_wide(&format!("Local\\StudioApps-Quit-snapclip{}", suffix));
        std::thread::spawn(move || unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            if !event.is_null() && WaitForSingleObject(event, INFINITE) == 0 {
                on_quit();
            }
        });
    }

    pub fn hook_running() -> bool {
        HOOK.lock().map(|h| h.is_some()).unwrap_or(false)
    }

    pub fn ensure_single_instance_or_restore() -> bool {
        let mutex_name = instance_name("Mutex");
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
            if !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                let wake_name = instance_name("Wake");
                let wake = OpenEventW(EVENT_MODIFY_STATE, 0, wake_name.as_ptr());
                if !wake.is_null() {
                    SetEvent(wake);
                    CloseHandle(wake);
                }
                let title = to_wide("SnapClip");
                let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
                if !hwnd.is_null() {
                    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    let restored = (ex_style & !(WS_EX_TOOLWINDOW as isize)) | WS_EX_APPWINDOW as isize;
                    if restored != ex_style {
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, restored);
                    }
                    ShowWindow(hwnd, SW_SHOW);
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
                return false;
            }
            true
        }
    }

    unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
            let pressed = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
            if kb.vkCode as u16 == VK_S && !pressed {
                S_HELD.store(false, Ordering::SeqCst);
            } else if kb.vkCode as u16 == VK_S {
                let win_down = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0
                    || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
                let shift_down = (GetAsyncKeyState(VK_LSHIFT as i32) as u16 & 0x8000) != 0
                    || (GetAsyncKeyState(VK_RSHIFT as i32) as u16 & 0x8000) != 0;
                if win_down && shift_down {
                    if !S_HELD.swap(true, Ordering::SeqCst) {
                        if let Ok(guard) = APP_HANDLE.lock() {
                            if let Some(app) = guard.as_ref() {
                                crate::run_tool(app, crate::hotkeys::Tool::Region);
                            }
                        }
                    }
                    return 1;
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn set_snipping_tool_replacement(enabled: bool, app: Option<AppHandle>) -> Result<(), String> {
        if !enabled {
            stop_snipping_tool_hook();
            return Ok(());
        }

        if let Some(handle) = app {
            if let Ok(mut guard) = APP_HANDLE.lock() {
                *guard = Some(handle);
            }
        }

        let mut hook_slot = HOOK.lock().map_err(|_| "Keyboard hook lock poisoned".to_string())?;
        if hook_slot.is_some() {
            return Ok(());
        }

        let (tx, rx) = std::sync::mpsc::channel::<Result<u32, String>>();
        let thread = std::thread::spawn(move || unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let hook: HHOOK = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(ll_keyboard_proc),
                std::ptr::null_mut() as HINSTANCE,
                0,
            );
            if hook.is_null() {
                let _ = tx.send(Err("Windows refused the Win+Shift+S shortcut".to_string()));
                return;
            }
            S_HELD.store(false, Ordering::SeqCst);
            let _ = tx.send(Ok(GetCurrentThreadId()));

            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        });

        let thread_id = rx.recv().map_err(|_| "Keyboard hook thread exited unexpectedly".to_string())??;
        *hook_slot = Some(Hook { thread_id, thread });
        Ok(())
    }

    pub fn start_single_instance_wake_listener(app: AppHandle) {
        std::thread::spawn(move || {
            let wake_name = instance_name("Wake");
            unsafe {
                let ev = CreateEventW(std::ptr::null(), 0, 0, wake_name.as_ptr());
                if ev.is_null() {
                    return;
                }
                loop {
                    let wait = WaitForSingleObject(ev, INFINITE);
                    if wait != 0 {
                        break;
                    }
                    crate::main_window::show_soon(&app, true);
                }
                CloseHandle(ev);
            }
        });
    }

    pub fn stop_snipping_tool_hook() {
        let Some(hook) = HOOK.lock().ok().and_then(|mut h| h.take()) else {
            return;
        };
        unsafe {
            PostThreadMessageW(hook.thread_id, WM_QUIT, 0, 0);
        }
        let _ = hook.thread.join();
    }

    pub fn set_start_with_windows(
        enabled: bool,
        exe_path: &Path,
        minimized_to_tray: bool,
    ) -> Result<bool, String> {
        let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = to_wide("SnapClip");
        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
            if status != 0 {
                return Err(format!("Failed to open HKCU Run key (code {})", status));
            }
            let res = if enabled {
                let cmd = format_startup_command(&exe_path.display().to_string(), minimized_to_tray);
                let wide_val = to_wide(&cmd);
                let byte_len = (wide_val.len() * 2) as u32;
                let s = RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_val.as_ptr() as *const u8,
                    byte_len,
                );
                if s == 0 {
                    Ok(true)
                } else {
                    Err(format!("Failed to write startup Run entry (code {})", s))
                }
            } else {
                let _ = RegDeleteValueW(hkey, value_name.as_ptr());
                Ok(false)
            };
            let _ = RegCloseKey(hkey);
            res
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use std::path::Path;
    use tauri::AppHandle;

    pub fn hook_running() -> bool {
        false
    }

    pub fn ensure_single_instance_or_restore() -> bool {
        true
    }

    pub fn start_single_instance_wake_listener(_app: AppHandle) {}

    pub fn set_snipping_tool_replacement(_enabled: bool, _app: Option<AppHandle>) -> Result<(), String> {
        Ok(())
    }

    pub fn stop_snipping_tool_hook() {}

    pub fn set_start_with_windows(
        enabled: bool,
        _exe_path: &Path,
        _minimized_to_tray: bool,
    ) -> Result<bool, String> {
        Ok(enabled)
    }
}

pub fn start_single_instance_wake_listener(app: AppHandle) {
    win_impl::start_single_instance_wake_listener(app);
}

pub fn ensure_single_instance_or_restore() -> bool {
    win_impl::ensure_single_instance_or_restore()
}

pub fn set_snipping_tool_replacement(
    enabled: bool,
    app: Option<AppHandle>,
) -> Result<SnippingToolStatus, String> {
    win_impl::set_snipping_tool_replacement(enabled, app)?;
    Ok(get_snipping_tool_status(enabled))
}

pub fn stop_snipping_tool_hook() {
    win_impl::stop_snipping_tool_hook();
}

pub fn set_start_with_windows(
    enabled: bool,
    exe_path: &Path,
    minimized_to_tray: bool,
) -> Result<bool, String> {
    win_impl::set_start_with_windows(enabled, exe_path, minimized_to_tray)
}

pub fn trim_idle_working_set(app: &AppHandle) {
    use tauri::Manager;
    if app.webview_windows().is_empty() {
        trim_process_working_set();
    }
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(450));
        if app2.webview_windows().is_empty() {
            trim_process_working_set();
        }
    });
}

fn trim_process_working_set() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }
}

#[cfg(windows)]
pub use win_impl::listen_for_quit;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn switching_the_hook_off_and_on_quickly_never_leaves_it_stuck() {
        for _ in 0..20 {
            assert!(set_snipping_tool_replacement(true, None).unwrap().active);
            assert!(!set_snipping_tool_replacement(false, None).unwrap().active);
        }
        assert!(set_snipping_tool_replacement(true, None).unwrap().active);
        stop_snipping_tool_hook();
        assert!(!get_snipping_tool_status(false).active);
    }

    #[test]
    fn format_startup_command_respects_minimized_to_tray_flag() {
        assert_eq!(
            format_startup_command("C:\\Program Files\\SnapClip\\snapclip.exe", true),
            "\"C:\\Program Files\\SnapClip\\snapclip.exe\" --tray"
        );
        assert_eq!(
            format_startup_command("C:\\Program Files\\SnapClip\\snapclip.exe", false),
            "\"C:\\Program Files\\SnapClip\\snapclip.exe\""
        );
    }

    #[test]
    fn disabled_hotkey_char_helpers_preserve_existing_entries() {
        assert_eq!(add_disabled_hotkey_char("", 'S'), "S");
        assert_eq!(add_disabled_hotkey_char("LW", 'S'), "LWS");
        assert_eq!(add_disabled_hotkey_char("LWS", 'S'), "LWS");
        assert_eq!(add_disabled_hotkey_char("Lws", 'S'), "Lws");

        assert_eq!(remove_disabled_hotkey_char("LWS", 'S'), "LW");
        assert_eq!(remove_disabled_hotkey_char("SLW", 'S'), "LW");
        assert_eq!(remove_disabled_hotkey_char("S", 'S'), "");
        assert_eq!(remove_disabled_hotkey_char("LW", 'S'), "LW");
    }
}
