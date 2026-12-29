//! Native window-focus tracking for each desktop platform.
//!
//! Clicking the floating control on Windows activates that control window, so
//! AVA remembers the last external foreground window and hands focus back
//! before inserting the transcript. X11 uses `_NET_ACTIVE_WINDOW`; Wayland
//! intentionally has no global focus API, so focus tracking is disabled there
//! and AVA relies on the editor keeping focus (see README).

use raw_window_handle::RawWindowHandle;

/// Whether this Linux desktop session is Wayland. Wayland compositors do not
/// provide portable global hotkeys, active-window inspection or focus return
/// for ordinary applications, so AVA adapts its behavior accordingly.
pub fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|value| value.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::FocusTracker;

#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
pub use x11::FocusTracker;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod other;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub use other::FocusTracker;

/// Moves the floating control to the bottom centre of the usable work area
/// (above the Windows taskbar or Linux panel). Returns whether the window was
/// moved; Wayland intentionally has no way to position a toplevel window.
/// Whether the floating control can be clicked without the platform moving
/// keyboard focus away from the editor. X11 uses an override-redirect window;
/// Windows and Wayland use a normal window that does take focus.
pub fn control_is_nonactivating() -> bool {
    #[cfg(target_os = "linux")]
    {
        !is_wayland_session() && std::env::var_os("DISPLAY").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn place_control_window(handle: RawWindowHandle) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::place_control(handle)
    }
    #[cfg(target_os = "linux")]
    {
        x11::place_control(handle)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = handle;
        false
    }
}
