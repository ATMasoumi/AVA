//! Windows foreground-window tracking and focus restoration.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOPMOST, IsWindow, SWP_NOACTIVATE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
};

/// Moves the floating control to the bottom centre of the work area of the
/// monitor under the mouse, so it sits above the taskbar.
pub fn place_control(handle: RawWindowHandle) -> bool {
    let RawWindowHandle::Win32(handle) = handle else {
        return false;
    };
    let hwnd = handle.hwnd.get() as HWND;
    unsafe {
        let mut window_rect = RECT::default();
        if GetWindowRect(hwnd, &mut window_rect) == 0 {
            return false;
        }
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor) == 0 {
            cursor = POINT { x: 0, y: 0 };
        }
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let work = info.rcWork;
        if work.right <= work.left || work.bottom <= work.top {
            return false;
        }
        let width = window_rect.right - window_rect.left;
        let height = window_rect.bottom - window_rect.top;
        let x = work.left + ((work.right - work.left) - width) / 2;
        let y = work.bottom - height - 10;
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) != 0
    }
}

#[derive(Clone)]
pub struct FocusTracker {
    last: Arc<AtomicU64>,
}

impl FocusTracker {
    pub fn start() -> Self {
        let last = Arc::new(AtomicU64::new(0));
        let tracker_last = last.clone();
        let _ = thread::Builder::new()
            .name("ava-focus-win".into())
            .spawn(move || track(tracker_last));
        Self { last }
    }

    /// Query the foreground window directly so a hotkey press immediately after
    /// switching apps never targets a stale window from the polling cache.
    pub fn current_external(&self) -> Option<u64> {
        let foreground = unsafe { GetForegroundWindow() };
        if foreground.is_null() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(foreground, &mut pid) };
        let class = window_class(foreground);
        if pid == 0 || pid == unsafe { GetCurrentProcessId() } || is_shell_class(&class) {
            None
        } else {
            Some(foreground as usize as u64)
        }
    }

    pub fn last_external(&self) -> Option<u64> {
        match self.last.load(Ordering::Relaxed) {
            0 => None,
            window => Some(window),
        }
    }

    /// Give focus back to the editor window that was active before the user
    /// clicked AVA's floating control, then wait briefly for Windows to finish
    /// the activation so the synthetic Ctrl+V reaches the editor.
    pub fn restore(&self, target: Option<u64>) -> bool {
        let Some(target) = target else {
            return false;
        };
        if target == 0 || target == u64::MAX {
            return false;
        }
        let handle = target as usize as HWND;
        unsafe {
            if IsWindow(handle) == 0 {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(handle, &mut pid);
            if pid == 0 || pid == GetCurrentProcessId() {
                return false;
            }
            if GetForegroundWindow() == handle {
                return true;
            }
            // A synthetic Alt tap lets this foreground process hand activation
            // to another window despite the foreground lock.
            keybd_event(VK_MENU as u8, 0, 0, 0);
            keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
            SetForegroundWindow(handle);
            thread::sleep(Duration::from_millis(70));
            if GetForegroundWindow() == handle {
                return true;
            }
            SetForegroundWindow(handle);
            thread::sleep(Duration::from_millis(90));
            GetForegroundWindow() == handle
        }
    }

    pub fn can_blind_paste(&self) -> bool {
        false
    }
}

fn window_class(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize])
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn track(last: Arc<AtomicU64>) {
    let own_pid = unsafe { GetCurrentProcessId() };
    loop {
        let foreground = unsafe { GetForegroundWindow() };
        if !foreground.is_null() {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(foreground, &mut pid) };
            let class = window_class(foreground);
            if pid != 0 && pid != own_pid && !is_shell_class(&class) {
                last.store(foreground as usize as u64, Ordering::Relaxed);
            }
        }
        thread::sleep(Duration::from_millis(70));
    }
}
