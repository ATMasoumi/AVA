//! Text insertion worker: owns the clipboard and synthetic keyboard so the UI
//! thread never blocks on clipboard ownership or key delays.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use uuid::Uuid;

use crate::platform::FocusTracker;

/// How long the clipboard must stay owned after Ctrl+V. X11/Wayland apps read
/// clipboard contents asynchronously, so we cannot restore earlier.
const CLIPBOARD_GRACE: Duration = Duration::from_millis(600);
/// Time for the user to release the remaining modifiers of a hold-hotkey.
const MODIFIER_GRACE: Duration = Duration::from_millis(90);

#[derive(Debug)]
pub enum InputCommand {
    Live {
        id: Uuid,
        /// External window to type into (`None` for a blind Wayland attempt).
        target: Option<u64>,
        allow_blind: bool,
        text: String,
    },
    Finish {
        id: Uuid,
        target: Option<u64>,
        allow_blind: bool,
        text: String,
        restore_clipboard: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishOutcome {
    Inserted,
    /// There was no external editor to focus; the transcript is on the clipboard.
    NoTarget,
    /// Insertion failed. The text is on the clipboard for a manual paste.
    Failed(String),
}

#[derive(Debug)]
pub enum InputEvent {
    LiveFailed { id: Uuid, message: String },
    Finished { id: Uuid, outcome: FinishOutcome },
}

pub struct InputHandle {
    pub commands: Sender<InputCommand>,
    pub events: Receiver<InputEvent>,
}

pub fn spawn(focus: FocusTracker) -> InputHandle {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("ava-input".into())
        .spawn(move || {
            let mut worker = InputWorker {
                focus,
                events: event_tx,
                applied: String::new(),
                applied_id: None,
            };
            while let Ok(command) = command_rx.recv() {
                worker.handle(command);
            }
        });
    InputHandle {
        commands: command_tx,
        events: event_rx,
    }
}

struct InputWorker {
    focus: FocusTracker,
    events: Sender<InputEvent>,
    /// Text this worker has already typed into the current editor.
    applied: String,
    applied_id: Option<Uuid>,
}

impl InputWorker {
    fn emit(&self, event: InputEvent) {
        let _ = self.events.send(event);
    }

    fn handle(&mut self, command: InputCommand) {
        match command {
            InputCommand::Live {
                id,
                target,
                allow_blind,
                text,
            } => self.live(id, target, allow_blind, text),
            InputCommand::Finish {
                id,
                target,
                allow_blind,
                text,
                restore_clipboard,
            } => self.finish(id, target, allow_blind, text, restore_clipboard),
        }
    }

    fn focus_ready(&self, target: Option<u64>, allow_blind: bool) -> bool {
        match target {
            // Hotkey and tray dictation never take focus away from the editor.
            // Even if the window manager refuses an explicit refocus (or there
            // is no usable window handle), synthetic input into whatever is
            // focused is still the right thing to try. Click dictation sets
            // `allow_blind = false` unless the platform can paste into the
            // focused editor without a window handle.
            Some(handle) => self.focus.restore(Some(handle)) || allow_blind,
            None => allow_blind,
        }
    }

    fn live(&mut self, id: Uuid, target: Option<u64>, allow_blind: bool, text: String) {
        if self.applied_id != Some(id) {
            self.applied_id = Some(id);
            self.applied.clear();
        }
        if self.applied == text {
            return;
        }
        if !self.focus_ready(target, allow_blind) {
            self.fail_live(
                id,
                "نوشتن زنده در این فیلد ممکن نشد؛ متن نهایی چسبانده می‌شود.",
            );
            return;
        }
        let prefix = common_prefix_len(&self.applied, &text);
        let backspaces = self.applied.chars().count().saturating_sub(prefix);
        let insertion: String = text.chars().skip(prefix).collect();
        if backspaces > 0 && !self.press_backspaces(backspaces) {
            self.fail_live(
                id,
                "نوشتن زنده در این فیلد ممکن نشد؛ متن نهایی چسبانده می‌شود.",
            );
            return;
        }
        // The editor now contains the common prefix (if backspaces worked).
        self.applied = text.chars().take(prefix).collect();
        if insertion.is_empty() {
            return;
        }
        match self.type_text(&insertion) {
            Ok(()) => {
                self.applied = text;
            }
            Err(_) => {
                self.fail_live(
                    id,
                    "نوشتن زنده در این فیلد ممکن نشد؛ متن نهایی چسبانده می‌شود.",
                );
            }
        }
    }

    fn fail_live(&self, id: Uuid, message: &str) {
        self.emit(InputEvent::LiveFailed {
            id,
            message: message.to_string(),
        });
    }

    fn finish(
        &mut self,
        id: Uuid,
        target: Option<u64>,
        allow_blind: bool,
        text: String,
        restore_clipboard: bool,
    ) {
        let typed = if self.applied_id == Some(id) {
            std::mem::take(&mut self.applied)
        } else {
            String::new()
        };
        if self.applied_id == Some(id) {
            self.applied_id = None;
        }

        if text.trim().is_empty() {
            // Nothing to type; remove text AVA typed live, if any.
            if !typed.is_empty() && self.focus_ready(target, allow_blind) {
                let _ = self.press_backspaces(typed.chars().count());
            }
            self.emit(InputEvent::Finished {
                id,
                outcome: FinishOutcome::Inserted,
            });
            return;
        }

        if !self.focus_ready(target, allow_blind) {
            let _ = leave_on_clipboard(&text);
            self.emit(InputEvent::Finished {
                id,
                outcome: FinishOutcome::NoTarget,
            });
            return;
        }

        // The user may still be holding the other half of a Ctrl+Alt chord.
        thread::sleep(MODIFIER_GRACE);

        let (backspaces, suffix) = if typed.is_empty() {
            (0, text.clone())
        } else {
            let prefix = common_prefix_len(&typed, &text);
            (
                typed.chars().count().saturating_sub(prefix),
                text.chars().skip(prefix).collect::<String>(),
            )
        };

        if suffix.is_empty() {
            // Live typing already produced the exact final text.
            if backspaces > 0 && !self.press_backspaces(backspaces) {
                self.emit(InputEvent::Finished {
                    id,
                    outcome: FinishOutcome::Failed("حذف متن ناتمام ممکن نشد.".into()),
                });
                return;
            }
            self.emit(InputEvent::Finished {
                id,
                outcome: FinishOutcome::Inserted,
            });
            return;
        }

        match paste_text(&text, &suffix, backspaces, restore_clipboard) {
            Ok(()) => self.emit(InputEvent::Finished {
                id,
                outcome: FinishOutcome::Inserted,
            }),
            Err(message) => {
                let _ = leave_on_clipboard(&text);
                self.emit(InputEvent::Finished {
                    id,
                    outcome: FinishOutcome::Failed(message),
                });
            }
        }
    }

    fn press_backspaces(&self, count: usize) -> bool {
        if count == 0 {
            return true;
        }
        let Ok(mut enigo) = new_enigo() else {
            return false;
        };
        for _ in 0..count {
            if enigo.key(Key::Backspace, Direction::Click).is_err() {
                return false;
            }
        }
        true
    }

    fn type_text(&self, text: &str) -> Result<(), String> {
        let mut enigo = new_enigo()?;
        enigo
            .text(text)
            .map_err(|error| format!("تایپ متن ممکن نشد: {error}"))
    }
}

fn new_enigo() -> Result<Enigo, String> {
    let mut settings = Settings::default();
    // X11 keymap remapping is slow by default; 2 ms keeps up with live typing.
    settings.linux_delay = 2;
    #[cfg(target_os = "linux")]
    if crate::platform::is_wayland_session() {
        // Use the compositor's virtual keyboard on Wayland. Do not silently
        // fall back to XWayland input: a native Wayland editor would never
        // receive the text, yet the insertion would look successful and the
        // clipboard fallback would be skipped.
        settings.x11_display = Some(String::new());
    }
    Enigo::new(&settings).map_err(|error| format!("شبیه‌سازی صفحه‌کلید ممکن نشد: {error}"))
}

/// Put text on the clipboard and paste it. `suffix` is what has not been typed
/// yet; `full_text` is used for the clipboard fallback if the paste fails.
fn paste_text(
    full_text: &str,
    suffix: &str,
    backspaces: usize,
    restore_clipboard: bool,
) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("دسترسی به کلیپ‌بورد ممکن نشد: {error}"))?;
    // Snapshot the previous plain-text clipboard before replacing it. Non-text
    // clipboard formats cannot be preserved through arboard; when restoring we
    // clear instead of leaving the transcript behind.
    let backup = if restore_clipboard {
        clipboard.get_text().ok()
    } else {
        None
    };
    clipboard
        .set_text(suffix.to_string())
        .map_err(|error| format!("نوشتن در کلیپ‌بورد ممکن نشد: {error}"))?;

    let mut enigo = new_enigo()?;
    if backspaces > 0 {
        for _ in 0..backspaces {
            enigo
                .key(Key::Backspace, Direction::Click)
                .map_err(|error| format!("حذف متن ناتمام ممکن نشد: {error}"))?;
        }
        thread::sleep(Duration::from_millis(35));
    }

    let paste_result = (|| -> Result<(), String> {
        enigo
            .key(Key::Control, Direction::Press)
            .map_err(|error| error.to_string())?;
        // On Windows, send virtual-key V rather than the character 'v':
        // Ctrl+V is a physical shortcut and must not depend on the active
        // keyboard layout (for example a Persian layout).
        #[cfg(target_os = "windows")]
        let paste = enigo.key(Key::V, Direction::Click);
        #[cfg(not(target_os = "windows"))]
        let paste = enigo.key(Key::Unicode('v'), Direction::Click);
        let release = enigo.key(Key::Control, Direction::Release);
        paste.map_err(|error| format!("ارسال Ctrl+V ممکن نشد: {error}"))?;
        release.map_err(|error| format!("رها کردن Ctrl ممکن نشد: {error}"))?;
        Ok(())
    })();

    match paste_result {
        Ok(()) => {
            // Keep the clipboard alive while the target reads it, then either
            // restore the previous plain-text clipboard or leave the full
            // transcript there (not just the suffix that was pasted).
            thread::sleep(CLIPBOARD_GRACE);
            if restore_clipboard {
                match backup {
                    Some(previous) => {
                        let _ = clipboard.set_text(previous);
                    }
                    None => {
                        let _ = clipboard.clear();
                    }
                }
            } else {
                let _ = clipboard.set_text(full_text.to_string());
            }
            Ok(())
        }
        Err(message) => {
            // Leave the full transcript on the clipboard for a manual paste.
            let _ = clipboard.set_text(full_text.to_string());
            Err(format!(
                "{message}. متن کامل در کلیپ‌بورد قرار گرفت؛ با Ctrl+V دستی بچسبانید."
            ))
        }
    }
}

fn leave_on_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|error| format!("دسترسی به کلیپ‌بورد ممکن نشد: {error}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|error| format!("نوشتن در کلیپ‌بورد ممکن نشد: {error}"))
}

pub fn common_prefix_len(left: &str, right: &str) -> usize {
    left.chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_prefix_counts_unicode_characters() {
        assert_eq!(common_prefix_len("سلام دنیا", "سلام دنیا!"), 9);
        assert_eq!(common_prefix_len("hello", "help"), 3);
        assert_eq!(common_prefix_len("", "پ"), 0);
    }

    #[test]
    fn persian_prefix_does_not_split_characters() {
        let typed = "سلام دنیا";
        let next = "سلام دنیای قشنگ";
        let prefix = common_prefix_len(typed, next);
        assert_eq!(typed.chars().count() - prefix, 0);
        let suffix: String = next.chars().skip(prefix).collect();
        assert_eq!(suffix, "ی قشنگ");
    }
}
