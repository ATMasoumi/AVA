//! Development fallback for hosts other than Linux/Windows (e.g. building and
//! previewing the UI on macOS). Not part of the shipped Linux/Windows builds.

#[derive(Clone, Default)]
pub struct FocusTracker;

impl FocusTracker {
    pub fn start() -> Self {
        Self
    }

    pub fn current_external(&self) -> Option<u64> {
        // On macOS the helper cannot inspect the foreground application, so
        // report "unknown external focus" and let insertion target whatever is
        // focused right now.
        Some(u64::MAX)
    }

    pub fn last_external(&self) -> Option<u64> {
        Some(u64::MAX)
    }

    /// Returns true without changing focus: this fallback cannot enumerate
    /// windows and is only used for local UI development.
    pub fn restore(&self, target: Option<u64>) -> bool {
        target.is_some()
    }

    pub fn can_blind_paste(&self) -> bool {
        false
    }
}
