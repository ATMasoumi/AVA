//! Persistent settings and dictation history.
//!
//! Settings and transcripts live in the user's data directory:
//!   Linux:   ~/.local/share/AVA/
//!   Windows: %APPDATA%\AVA\
//! Audio is never written to disk.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LanguageMode {
    #[default]
    Auto,
    Persian,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpeechLanguage {
    Persian,
    English,
}

impl SpeechLanguage {
    pub fn code(self) -> &'static str {
        match self {
            Self::Persian => "fa",
            Self::English => "en",
        }
    }

    pub fn model_name(self) -> &'static str {
        match self {
            Self::Persian => "fa",
            Self::English => "en-ru-uk",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Persian => "فارسی",
            Self::English => "English",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "fa" => Some(Self::Persian),
            "en" => Some(Self::English),
            _ => None,
        }
    }
}

impl LanguageMode {
    pub fn language(self) -> Option<SpeechLanguage> {
        match self {
            Self::Auto => None,
            Self::Persian => Some(SpeechLanguage::Persian),
            Self::English => Some(SpeechLanguage::English),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Auto => "تشخیص خودکار",
            Self::Persian => "فارسی",
            Self::English => "English",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum HotkeyChoice {
    #[default]
    F8,
    CtrlAltSpace,
    CtrlShiftSpace,
    CtrlAltD,
}

impl HotkeyChoice {
    pub fn label(self) -> &'static str {
        match self {
            Self::CtrlAltSpace => "Ctrl + Alt + Space",
            Self::CtrlShiftSpace => "Ctrl + Shift + Space",
            Self::CtrlAltD => "Ctrl + Alt + D",
            Self::F8 => "F8",
        }
    }

    pub fn hotkey(self) -> global_hotkey::hotkey::HotKey {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        match self {
            Self::CtrlAltSpace => {
                HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
            }
            Self::CtrlShiftSpace => {
                HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
            }
            Self::CtrlAltD => HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD),
            Self::F8 => HotKey::new(None, Code::F8),
        }
    }
}

fn default_hotkey() -> HotkeyChoice {
    HotkeyChoice::default()
}

fn default_live_typing() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: LanguageMode,
    /// Type text into the focused editor while speaking (hold-hotkey mode).
    /// Only effective with the unmodified F8 hold key; Ctrl/Alt chords are
    /// still held while speaking, so those fall back to final-text paste.
    #[serde(default = "default_live_typing")]
    pub live_typing: bool,
    /// Put the previous clipboard text back after a successful paste.
    pub restore_clipboard: bool,
    pub hotkey: HotkeyChoice,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: LanguageMode::Auto,
            live_typing: true,
            restore_clipboard: true,
            hotkey: default_hotkey(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    /// RFC 3339 timestamp in the local time zone.
    pub date: String,
    pub text: String,
    pub language: Option<String>,
}

impl Entry {
    pub fn display_date(&self) -> String {
        chrono::DateTime::parse_from_rfc3339(&self.date)
            .map(|date| date.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|_| self.date.clone())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HistoryFile {
    entries: Vec<Entry>,
}

pub fn data_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    #[cfg(target_os = "windows")]
    let dir = base.join("AVA");
    #[cfg(not(target_os = "windows"))]
    let dir = base.join("ava");
    dir
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

impl Config {
    pub fn load() -> Self {
        match fs::read_to_string(config_path())
            .ok()
            .and_then(|text| serde_json::from_str::<Config>(&text).ok())
        {
            Some(config) => config,
            None => Config::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|error| error.to_string())?;
        fs::rename(&tmp, &path).map_err(|error| error.to_string())
    }
}

pub fn load_history() -> (Vec<Entry>, Option<String>) {
    let path = history_path();
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Vec::new(), None);
        }
        Err(_) => {
            return (Vec::new(), Some("تاریخچهٔ ذخیره‌شده باز نشد.".to_string()));
        }
    };
    match serde_json::from_str::<HistoryFile>(&text) {
        Ok(file) => (file.entries, None),
        Err(_) => (Vec::new(), Some("تاریخچهٔ ذخیره‌شده باز نشد.".to_string())),
    }
}

pub fn save_history(entries: &[Entry]) -> Result<(), String> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_string_pretty(&HistoryFile {
        entries: entries.to_vec(),
    })
    .map_err(|error| error.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|error| error.to_string())?;
    fs::rename(&tmp, &path).map_err(|error| error.to_string())
}

/// Directory containing the TinyASR / TinyLID model files.
///
/// Search order:
/// 1. `AVA_RESOURCES` (explicit override)
/// 2. `<executable dir>/resources` (portable Windows/Linux bundle)
/// 3. `<executable dir>/../share/ava` (Linux install layout)
/// 4. `<repository>/Resources` (development builds)
pub fn resources_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("AVA_RESOURCES") {
        let path = PathBuf::from(path);
        if path.join("fa.tzf").is_file() {
            return Some(path);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let candidates = [
        exe_dir.join("resources"),
        exe_dir.join("Resources"),
        exe_dir.join("../share/ava"),
        exe_dir.join("../../Resources"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../Resources"),
    ];
    candidates
        .into_iter()
        .find(|dir| dir.join("fa.tzf").is_file() && dir.join("tinylid.bin").is_file())
}

pub fn now_rfc3339() -> String {
    chrono::Local::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_is_stable() {
        let config = Config::default();
        let json = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.language, LanguageMode::Auto);
        assert_eq!(parsed.hotkey, HotkeyChoice::F8);
        assert!(parsed.restore_clipboard);
        assert!(parsed.live_typing);
    }

    #[test]
    fn missing_config_fields_use_defaults() {
        let parsed: Config = serde_json::from_str(r#"{"language":"persian"}"#).unwrap();
        assert_eq!(parsed.language, LanguageMode::Persian);
        assert!(parsed.restore_clipboard);
        assert!(parsed.live_typing);
        assert_eq!(parsed.hotkey, HotkeyChoice::F8);
    }
}
