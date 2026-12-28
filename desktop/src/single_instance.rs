//! One AVA daemon per user session: duplicated launches exit quietly instead
//! of registering the hold-hotkey twice.

#[cfg(target_os = "linux")]
pub struct InstanceLock {
    _file: std::fs::File,
}

#[cfg(target_os = "linux")]
pub fn acquire() -> Option<InstanceLock> {
    use std::io::Write;
    use std::os::fd::AsRawFd;

    let dir = crate::config::data_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("ava.lock");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)
        .ok()?;

    unsafe extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }
    // LOCK_EX | LOCK_NB
    let result = unsafe { flock(file.as_raw_fd(), 2 | 4) };
    if result != 0 {
        return None;
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    Some(InstanceLock { _file: file })
}

#[cfg(target_os = "windows")]
pub struct InstanceLock {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(target_os = "windows")]
impl Drop for InstanceLock {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(target_os = "windows")]
pub fn acquire() -> Option<InstanceLock> {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = "Local\\AVA-Dictation-Singleton\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_exists {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(handle);
        }
        return None;
    }
    Some(InstanceLock { handle })
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub struct InstanceLock;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn acquire() -> Option<InstanceLock> {
    Some(InstanceLock)
}
