//! X11 focus tracking. Under Wayland this tracker stays idle because there is
//! no portable global active-window protocol.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use raw_window_handle::RawWindowHandle;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, StackMode,
    Window,
};

#[derive(Clone)]
pub struct FocusTracker {
    current: Arc<AtomicU64>,
    last: Arc<AtomicU64>,
    x11: bool,
    wayland: bool,
}

impl FocusTracker {
    pub fn start() -> Self {
        let wayland = crate::platform::is_wayland_session();
        let current = Arc::new(AtomicU64::new(0));
        let last = Arc::new(AtomicU64::new(0));
        let mut x11 = false;
        if !wayland && std::env::var_os("DISPLAY").is_some() {
            x11 = true;
            let current = current.clone();
            let last = last.clone();
            let _ = thread::Builder::new()
                .name("ava-focus-x11".into())
                .spawn(move || track(current, last));
        }
        Self {
            current,
            last,
            x11,
            wayland,
        }
    }

    /// The external window that is active right now. `None` when focus is on
    /// one of AVA's own windows or when the session is Wayland.
    ///
    /// This queries the X server directly (rather than using the tracker's
    /// cache) so a hotkey press right after switching apps targets the editor
    /// that is actually focused.
    pub fn current_external(&self) -> Option<u64> {
        if !self.x11 {
            return None;
        }
        if let Some(live) = live_external() {
            return live.map(|window| window as u64);
        }
        match self.current.load(Ordering::Relaxed) {
            0 => None,
            window => Some(window),
        }
    }

    /// The most recent external window that had focus.
    pub fn last_external(&self) -> Option<u64> {
        if !self.x11 {
            return None;
        }
        match self.last.load(Ordering::Relaxed) {
            0 => None,
            window => Some(window),
        }
    }

    /// Ask the window manager to focus the target window. Returns whether the
    /// request could be sent; focus changes asynchronously.
    pub fn restore(&self, target: Option<u64>) -> bool {
        if !self.x11 || self.wayland {
            return false;
        }
        let Some(target) = target else {
            return false;
        };
        if target == 0 || target > u32::MAX as u64 {
            return false;
        }
        let target = target as Window;
        let Ok((connection, screen)) = x11rb::connect(None) else {
            return false;
        };
        let root = connection.setup().roots[screen].root;
        // Ignore stale handles whose window has already been destroyed.
        if connection.get_window_attributes(target).is_err() {
            return false;
        }
        let active_atom = intern(&connection, b"_NET_ACTIVE_WINDOW");
        // Live typing asks for focus once per committed sentence while the
        // editor is already active; do not send a redundant activation request
        // (and add 70 ms) in that case.
        if let Some(active) = active_atom.and_then(|atom| active_window(&connection, root, atom)) {
            if active == target {
                return true;
            }
        }
        let Some(active_atom) = active_atom else {
            return false;
        };
        let event = ClientMessageEvent {
            response_type: x11rb::protocol::xproto::CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: target,
            type_: active_atom,
            // Source indication 1 = application, timestamp CurrentTime.
            data: [1u32, 0, 0, 0, 0].into(),
        };
        let sent = connection
            .send_event(
                false,
                root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .is_ok();
        let _ = connection.flush();
        if sent {
            thread::sleep(Duration::from_millis(70));
        }
        sent
    }
}

/// Moves the floating control above the desktop panel (EWMH work area), or
/// to the bottom edge if the window manager does not publish `_NET_WORKAREA`.
pub fn place_control(handle: RawWindowHandle) -> bool {
    let window_id = match handle {
        RawWindowHandle::Xlib(handle) => handle.window as Window,
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return false,
    };
    let Ok((connection, screen)) = x11rb::connect(None) else {
        return false;
    };
    let root = connection.setup().roots[screen].root;
    let Some(geometry) = connection
        .get_geometry(window_id)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return false;
    };
    let width = i64::from(geometry.width);
    let height = i64::from(geometry.height);
    let root_width = i64::from(connection.setup().roots[screen].width_in_pixels);
    let root_height = i64::from(connection.setup().roots[screen].height_in_pixels);
    let (mut work_x, mut work_y, mut work_w, mut work_h) = (0, 0, root_width, root_height);

    // _NET_WORKAREA holds one (x, y, width, height) tuple per desktop.
    if let Some(reply) = intern(&connection, b"_NET_WORKAREA").and_then(|atom| {
        connection
            .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 256)
            .ok()?
            .reply()
            .ok()
    }) {
        let values: Vec<u32> = reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default();
        let desktop = intern(&connection, b"_NET_CURRENT_DESKTOP")
            .and_then(|atom| {
                connection
                    .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 1)
                    .ok()?
                    .reply()
                    .ok()
            })
            .and_then(|reply| reply.value32().and_then(|mut iter| iter.next()))
            .unwrap_or(0) as usize;
        let offset = desktop.saturating_mul(4);
        if let Some(area) = values
            .get(offset..offset + 4)
            .or_else(|| values.get(0..4))
            .filter(|area| area[2] > 0 && area[3] > 0)
        {
            work_x = i64::from(area[0]);
            work_y = i64::from(area[1]);
            work_w = i64::from(area[2]);
            work_h = i64::from(area[3]);
        }
    }

    let x = (work_x + (work_w - width) / 2).max(work_x);
    let y = (work_y + work_h - height - 8).max(work_y);

    // The floating control is an override-redirect window on X11, so this
    // reaches the X server directly (no window-manager frame or placement
    // policy), pins it to the bottom edge of the work area and keeps it above
    // normal windows.
    let cookie = connection.configure_window(
        window_id,
        &ConfigureWindowAux::new()
            .x(x as i32)
            .y(y as i32)
            .stack_mode(StackMode::ABOVE),
    );
    let _ = connection.flush();
    // Wait for the X server to process the request before closing this
    // short-lived connection; closing immediately after a bare flush can drop
    // the ConfigureRequest before the window manager sees it.
    match cookie {
        Ok(cookie) => cookie.check().is_ok(),
        Err(_) => false,
    }
}

fn intern(connection: &impl Connection, name: &[u8]) -> Option<Atom> {
    connection
        .intern_atom(false, name)
        .ok()?
        .reply()
        .ok()
        .map(|reply| reply.atom)
}

fn active_window(connection: &impl Connection, root: Window, active_atom: Atom) -> Option<Window> {
    let reply = connection
        .get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    if reply.format != 32 {
        return None;
    }
    reply.value32()?.next()
}

fn owned_by_us(connection: &impl Connection, window: Window, pid_atom: Atom) -> bool {
    let pid = std::process::id();
    let Ok(cookie) = connection.get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
    else {
        return true;
    };
    let Ok(reply) = cookie.reply() else {
        return true;
    };
    reply
        .value32()
        .and_then(|mut values| values.next())
        .map(|value| value == pid)
        .unwrap_or(false)
}

/// Fallback for window managers that do not publish `_NET_ACTIVE_WINDOW`:
/// ask the X server which window currently has keyboard focus.
fn input_focus_window(connection: &impl Connection) -> Option<Window> {
    let reply = connection.get_input_focus().ok()?.reply().ok()?;
    // 0 = None, 1 = PointerRoot, anything else is an actual window id.
    (reply.focus > 1).then_some(reply.focus)
}

fn focused_window(
    connection: &impl Connection,
    root: Window,
    active_atom: Option<Atom>,
) -> Option<Window> {
    active_atom
        .and_then(|atom| active_window(connection, root, atom))
        .filter(|window| *window != 0)
        .or_else(|| input_focus_window(connection))
}

fn live_external() -> Option<Option<Window>> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots[screen].root;
    let active_atom = intern(&connection, b"_NET_ACTIVE_WINDOW");
    let pid_atom = intern(&connection, b"_NET_WM_PID");
    let Some(window) = focused_window(&connection, root, active_atom) else {
        return Some(None);
    };
    if pid_atom
        .map(|atom| owned_by_us(&connection, window, atom))
        .unwrap_or(false)
    {
        Some(None)
    } else {
        Some(Some(window))
    }
}

fn track(current: Arc<AtomicU64>, last: Arc<AtomicU64>) {
    let Ok((connection, screen)) = x11rb::connect(None) else {
        return;
    };
    let root = connection.setup().roots[screen].root;
    let active_atom = intern(&connection, b"_NET_ACTIVE_WINDOW");
    let pid_atom = intern(&connection, b"_NET_WM_PID");
    loop {
        let window = focused_window(&connection, root, active_atom).unwrap_or(0);
        let external = window != 0
            && !pid_atom
                .map(|atom| owned_by_us(&connection, window, atom))
                .unwrap_or(false);
        if external {
            current.store(window as u64, Ordering::Relaxed);
            last.store(window as u64, Ordering::Relaxed);
        } else {
            current.store(0, Ordering::Relaxed);
        }
        thread::sleep(Duration::from_millis(80));
    }
}
