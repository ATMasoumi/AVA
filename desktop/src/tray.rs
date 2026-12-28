//! System-tray icon and menu, shared by Windows and Linux.
//!
//! Linux uses the pure-Rust KSNI (StatusNotifierItem) backend so AVA does not
//! need GTK or libappindicator installed. The tray is optional: if no tray
//! host is available the daemon keeps running with its hotkey and floating
//! control.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::config::{Config, LanguageMode};

pub const ID_HISTORY: &str = "ava.history";
pub const ID_TOGGLE: &str = "ava.toggle";
pub const ID_AUTO: &str = "ava.lang.auto";
pub const ID_PERSIAN: &str = "ava.lang.fa";
pub const ID_ENGLISH: &str = "ava.lang.en";
pub const ID_LIVE: &str = "ava.live";
pub const ID_QUIT: &str = "ava.quit";

#[derive(Debug, Clone)]
pub enum TrayAction {
    ShowHistory,
    ToggleDictation,
    SetLanguage(LanguageMode),
    ToggleLiveTyping,
    Quit,
}

pub struct TrayHandle {
    _icon: TrayIcon,
    toggle: MenuItem,
    auto: CheckMenuItem,
    persian: CheckMenuItem,
    english: CheckMenuItem,
    live: CheckMenuItem,
}

impl TrayHandle {
    pub fn sync(&self, config: &Config, recording: bool) {
        self.toggle.set_text(if recording {
            "توقف دیکته"
        } else {
            "شروع دیکته"
        });
        self.auto.set_checked(config.language == LanguageMode::Auto);
        self.persian
            .set_checked(config.language == LanguageMode::Persian);
        self.english
            .set_checked(config.language == LanguageMode::English);
        self.live.set_checked(config.live_typing);
    }
}

pub fn setup(config: &Config, recording: bool) -> Option<TrayHandle> {
    let (rgba, width, height) = crate::icon::rgba(32)?;
    let icon = tray_icon::Icon::from_rgba(rgba, width, height).ok()?;

    let history = MenuItem::with_id(ID_HISTORY, "تاریخچهٔ دیکته", true, None);
    let toggle = MenuItem::with_id(
        ID_TOGGLE,
        if recording {
            "توقف دیکته"
        } else {
            "شروع دیکته"
        },
        true,
        None,
    );
    let auto = CheckMenuItem::with_id(
        ID_AUTO,
        "تشخیص خودکار زبان",
        true,
        config.language == LanguageMode::Auto,
        None,
    );
    let persian = CheckMenuItem::with_id(
        ID_PERSIAN,
        "فارسی",
        true,
        config.language == LanguageMode::Persian,
        None,
    );
    let english = CheckMenuItem::with_id(
        ID_ENGLISH,
        "English",
        true,
        config.language == LanguageMode::English,
        None,
    );
    let live = CheckMenuItem::with_id(
        ID_LIVE,
        "تایپ زنده هنگام صحبت (F8)",
        true,
        config.live_typing,
        None,
    );
    let quit = MenuItem::with_id(ID_QUIT, "خروج از AVA", true, None);

    let separator_top = PredefinedMenuItem::separator();
    let separator_languages = PredefinedMenuItem::separator();
    let separator_bottom = PredefinedMenuItem::separator();
    let items: [&dyn tray_icon::menu::IsMenuItem; 10] = [
        &history,
        &toggle,
        &separator_top,
        &auto,
        &persian,
        &english,
        &separator_languages,
        &live,
        &separator_bottom,
        &quit,
    ];
    let menu = Menu::with_items(&items).ok()?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("AVA — دیکتهٔ آفلاین فارسی و English")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()?;

    Some(TrayHandle {
        _icon: tray,
        toggle,
        auto,
        persian,
        english,
        live,
    })
}

/// Drains pending tray events. Called from the UI polling subscription.
pub fn poll_actions() -> Vec<TrayAction> {
    let mut actions = Vec::new();
    while let Ok(event) = MenuEvent::receiver().try_recv() {
        let action = match event.id().as_ref() {
            ID_HISTORY => Some(TrayAction::ShowHistory),
            ID_TOGGLE => Some(TrayAction::ToggleDictation),
            ID_AUTO => Some(TrayAction::SetLanguage(LanguageMode::Auto)),
            ID_PERSIAN => Some(TrayAction::SetLanguage(LanguageMode::Persian)),
            ID_ENGLISH => Some(TrayAction::SetLanguage(LanguageMode::English)),
            ID_LIVE => Some(TrayAction::ToggleLiveTyping),
            ID_QUIT => Some(TrayAction::Quit),
            _ => None,
        };
        if let Some(action) = action {
            actions.push(action);
        }
    }
    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => actions.push(TrayAction::ShowHistory),
            _ => {}
        }
    }
    actions
}
