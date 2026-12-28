//! AVA desktop application: daemon state, dictation flow, and Iced views.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use iced::theme;
use iced::widget::{button, column, container, image, row, scrollable, space, text, toggler};
use iced::{
    Alignment, Border, Color, Element, Fill, Font, Length, Padding, Point, Shadow, Size,
    Subscription, Task, Theme, window,
};
use uuid::Uuid;

use crate::audio::{Microphone, microphone_level};
use crate::config::{self, Config, Entry, HotkeyChoice, LanguageMode, SpeechLanguage};
use crate::icon;
use crate::input::{FinishOutcome, InputCommand, InputEvent, InputHandle};
use crate::platform::FocusTracker;
use crate::recognition::{self, RecognitionCommand, RecognitionEvent, RecognitionHandle};
use crate::tray::{self, TrayAction, TrayHandle};

// AVA's palette, carried over from the macOS SwiftUI build.
const BG: Color = Color::from_rgb(0.075, 0.083, 0.101);
const SURFACE: Color = Color::from_rgb(0.118, 0.130, 0.152);
const RAISED: Color = Color::from_rgb(0.185, 0.202, 0.230);
const BORDER: Color = Color::from_rgb(0.24, 0.27, 0.31);
const SILVER: Color = Color::from_rgb(0.89, 0.92, 0.96);
const MUTED: Color = Color::from_rgb(0.64, 0.69, 0.76);
const ACCENT: Color = Color::from_rgb(0.36, 0.62, 1.0);
const SUCCESS: Color = Color::from_rgb(0.34, 0.83, 0.61);
const DANGER: Color = Color::from_rgb(1.0, 0.36, 0.42);
const WARN: Color = Color::from_rgb(1.0, 0.78, 0.34);
const CLEAR: Color = Color::TRANSPARENT;

const CONTROL_WIDTH: f32 = 438.0;
const CONTROL_HEIGHT: f32 = 104.0;
const HISTORY_WIDTH: f32 = 760.0;
const HISTORY_HEIGHT: f32 = 610.0;
const LIVE_INTERVAL: Duration = Duration::from_millis(320);
const NO_AUDIO_TIMEOUT: Duration = Duration::from_secs(3);

fn font_regular() -> Font {
    Font::with_name("Vazirmatn")
}

fn font_bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::with_name("Vazirmatn")
    }
}

pub fn run() -> iced::Result {
    iced::daemon(App::boot, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .style(|_state, _theme| theme::Style {
            // The floating control is a transparent window with a rounded
            // panel; the history window paints its own opaque background.
            background_color: Color::TRANSPARENT,
            text_color: SILVER,
        })
        .subscription(App::subscription)
        .font(include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf").as_slice())
        .default_font(font_regular())
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Hotkey,
    Control,
    Tray,
}

struct Run {
    id: Uuid,
    trigger: Trigger,
    finishing: bool,
    inserting: bool,
    accepting_text: bool,
    detected: Option<SpeechLanguage>,
    target: Option<u64>,
    allow_blind: bool,
    live_enabled: bool,
    live_failed: bool,
    started: Instant,
    received_audio: bool,
    last_live_text: String,
    last_live_sent: Instant,
}

struct Draft {
    text: String,
    language: Option<SpeechLanguage>,
    finishing: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    Noop,
    Poll,
    HistoryOpened(window::Id),
    ControlOpened(window::Id),
    WindowClosed(window::Id),
    ChooseLanguage(LanguageMode),
    ToggleLiveTyping(bool),
    ToggleRestoreClipboard(bool),
    ChooseHotkey(HotkeyChoice),
    ToggleSettings,
    ControlStart,
    ControlFinish,
    ControlCancel,
    ShowHistory,
    CopyEntry(Uuid),
    RequestClearHistory,
    ConfirmClearHistory,
    CancelClearHistory,
    Quit,
}

pub struct App {
    history_id: Option<window::Id>,
    control_id: Option<window::Id>,
    config: Config,
    history: Vec<Entry>,
    draft: Option<Draft>,
    run: Option<Run>,
    settings_open: bool,
    confirm_clear: bool,
    failure: Option<String>,
    notice: Option<String>,
    notice_until: Option<Instant>,
    models_ready: bool,
    models_failed: Option<String>,
    hotkey_error: Option<String>,
    level: f32,
    level_target: f32,
    pulse: u64,
    recognition: RecognitionHandle,
    input: InputHandle,
    audio_tx: Sender<Vec<f32>>,
    audio_rx: Receiver<Vec<f32>>,
    microphone: Microphone,
    focus: FocusTracker,
    hotkey_manager: Option<GlobalHotKeyManager>,
    registered_hotkey: Option<HotKey>,
    tray: Option<TrayHandle>,
    window_icon: Option<window::Icon>,
    /// A freshly mapped X11 window is not managed by the window manager yet,
    /// so _NET_MOVERESIZE_WINDOW can arrive too early. Retry placement a few
    /// times over the first ~1.5 s; this also re-asserts topmost on Windows.
    control_placements_left: u8,
    control_place_next: Instant,
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        let config = Config::load();
        let (history, history_notice) = config::load_history();
        let resources = config::resources_dir().unwrap_or_else(|| PathBuf::from("resources"));
        let recognition = recognition::spawn(resources.clone());
        let _ = recognition
            .commands
            .send(RecognitionCommand::Prewarm(config.language));
        let focus = FocusTracker::start();
        let input = crate::input::spawn(focus.clone());
        let (audio_tx, audio_rx) = mpsc::channel();
        let window_icon = icon::rgba(256)
            .and_then(|(rgba, width, height)| window::icon::from_rgba(rgba, width, height).ok());
        let tray = tray::setup(&config, false);

        let (history_id, history_task) = window::open(history_settings(window_icon.clone()));
        let (control_id, control_task) = window::open(control_settings(window_icon.clone()));

        let mut app = Self {
            history_id: Some(history_id),
            control_id: Some(control_id),
            config,
            history,
            draft: None,
            run: None,
            settings_open: false,
            confirm_clear: false,
            failure: None,
            notice: history_notice,
            notice_until: None,
            models_ready: false,
            models_failed: None,
            hotkey_error: None,
            level: 0.0,
            level_target: 0.0,
            pulse: 0,
            recognition,
            input,
            audio_tx,
            audio_rx,
            microphone: Microphone::new(),
            focus,
            hotkey_manager: None,
            registered_hotkey: None,
            tray,
            window_icon,
            control_placements_left: 0,
            control_place_next: Instant::now(),
        };
        app.install_hotkey();
        app.refresh_tray();
        let tasks = Task::batch([
            history_task.map(Message::HistoryOpened),
            control_task.map(Message::ControlOpened),
        ]);
        (app, tasks)
    }

    fn title(&self, window_id: window::Id) -> String {
        if Some(window_id) == self.control_id {
            "AVA — کنترل دیکته".to_string()
        } else {
            "AVA — تاریخچهٔ دیکته".to_string()
        }
    }

    fn theme(&self, _window_id: window::Id) -> Theme {
        Theme::custom(
            "AVA Dark",
            iced::theme::Palette {
                background: BG,
                text: SILVER,
                primary: ACCENT,
                success: SUCCESS,
                warning: WARN,
                danger: DANGER,
            },
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(Duration::from_millis(33)).map(|_| Message::Poll),
            window::close_events().map(Message::WindowClosed),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Noop => Task::none(),
            Message::Poll => self.poll(),
            Message::HistoryOpened(id) => {
                self.history_id = Some(id);
                Task::none()
            }
            Message::ControlOpened(id) => {
                self.control_id = Some(id);
                // The compositor/WM may have placed the floating control over
                // the taskbar/panel; move it into the usable work area now and
                // retry via `poll` while the window manager finishes mapping it.
                self.control_placements_left = 6;
                self.control_place_next = Instant::now();
                self.place_control(id)
            }
            Message::WindowClosed(id) => {
                if Some(id) == self.history_id {
                    self.history_id = None;
                }
                if Some(id) == self.control_id {
                    self.control_id = None;
                    self.control_placements_left = 0;
                }
                Task::none()
            }
            Message::ChooseLanguage(mode) => {
                self.choose_language(mode);
                Task::none()
            }
            Message::ToggleLiveTyping(value) => {
                self.set_live_typing(value);
                Task::none()
            }
            Message::ToggleRestoreClipboard(value) => {
                self.config.restore_clipboard = value;
                self.save_config();
                Task::none()
            }
            Message::ChooseHotkey(choice) => {
                self.choose_hotkey(choice);
                Task::none()
            }
            Message::ToggleSettings => {
                self.settings_open = !self.settings_open;
                self.confirm_clear = false;
                Task::none()
            }
            Message::ControlStart => {
                self.begin_dictation(Trigger::Control);
                Task::none()
            }
            Message::ControlFinish => {
                self.stop_dictation(false);
                Task::none()
            }
            Message::ControlCancel => {
                self.cancel_dictation();
                Task::none()
            }
            Message::ShowHistory => self.show_history(),
            Message::CopyEntry(id) => {
                if let Some(entry) = self.history.iter().find(|entry| entry.id == id) {
                    let text = entry.text.clone();
                    self.set_notice("متن دیکته در کلیپ‌بورد کپی شد.", 2.5);
                    return iced::clipboard::write(text);
                }
                Task::none()
            }
            Message::RequestClearHistory => {
                self.confirm_clear = true;
                Task::none()
            }
            Message::CancelClearHistory => {
                self.confirm_clear = false;
                Task::none()
            }
            Message::ConfirmClearHistory => {
                self.history.clear();
                self.confirm_clear = false;
                match config::save_history(&self.history) {
                    Ok(()) => self.set_notice("تاریخچه پاک شد.", 3.0),
                    Err(_) => self.failure = Some("پاک کردن تاریخچه از دیسک ممکن نشد.".into()),
                }
                Task::none()
            }
            Message::Quit => {
                self.shutdown();
                iced::exit()
            }
        }
    }

    // ------------------------------------------------------------------
    // Dictation lifecycle
    // ------------------------------------------------------------------

    fn begin_dictation(&mut self, trigger: Trigger) {
        if self.run.is_some() {
            return;
        }
        if let Some(message) = self.models_failed.clone() {
            self.failure = Some(message);
            return;
        }
        if self.control_id.is_none() && trigger == Trigger::Control {
            return;
        }

        let id = Uuid::new_v4();
        let target = match trigger {
            Trigger::Hotkey => self.focus.current_external(),
            Trigger::Control => self.focus.last_external(),
            Trigger::Tray => self
                .focus
                .current_external()
                .or_else(|| self.focus.last_external()),
        };
        // On Wayland there is no way to return focus from the floating control
        // to the editor. Clicking the control therefore leaves the finished
        // transcript on the clipboard instead of pasting it into AVA itself.
        // Tray-triggered dictation keeps the editor focused and may type blindly.
        let allow_blind = self.focus.can_blind_paste() && trigger != Trigger::Control;
        // Live typing is tied to the F8 setting (the only choice that does not
        // keep Ctrl/Alt modifiers held while speaking) and is off for the
        // floating control, whose clicks temporarily take focus.
        let live_enabled = self.config.live_typing
            && self.config.hotkey == HotkeyChoice::F8
            && trigger != Trigger::Control;
        let initial_language = self.config.language.language();

        let _ = self.recognition.commands.send(RecognitionCommand::Begin {
            id,
            mode: self.config.language,
        });
        if let Err(message) = self.microphone.start(self.audio_tx.clone()) {
            let _ = self
                .recognition
                .commands
                .send(RecognitionCommand::End { id, discard: true });
            self.failure = Some(message);
            return;
        }

        self.failure = None;
        self.notice = None;
        self.notice_until = None;
        self.level = 0.0;
        self.level_target = 0.0;
        self.run = Some(Run {
            id,
            trigger,
            finishing: false,
            inserting: false,
            accepting_text: true,
            detected: initial_language,
            target,
            allow_blind,
            live_enabled,
            live_failed: false,
            started: Instant::now(),
            received_audio: false,
            last_live_text: String::new(),
            last_live_sent: Instant::now(),
        });
        self.draft = Some(Draft {
            text: String::new(),
            language: initial_language,
            finishing: false,
        });
        self.refresh_tray();
    }

    fn stop_dictation(&mut self, discard: bool) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.finishing {
            return;
        }
        run.finishing = true;
        let accepting = run.accepting_text && !discard;
        run.accepting_text = accepting;
        let id = run.id;
        let target = run.target;
        let allow_blind = run.allow_blind;
        let clean_live = run.live_enabled && !run.live_failed;
        self.microphone.stop();
        if accepting {
            if let Some(draft) = self.draft.as_mut() {
                draft.finishing = true;
            }
        } else {
            self.draft = None;
        }
        let _ = self.recognition.commands.send(RecognitionCommand::End {
            id,
            discard: !accepting,
        });
        if !accepting && clean_live {
            // Remove any text typed live before cancellation/error.
            let _ = self.input.commands.send(InputCommand::Finish {
                id,
                target,
                allow_blind,
                text: String::new(),
                restore_clipboard: false,
            });
        }
        self.refresh_tray();
    }

    fn cancel_dictation(&mut self) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.finishing {
            return;
        }
        run.accepting_text = false;
        self.stop_dictation(true);
    }

    fn abort_without_audio(&mut self) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.finishing || run.received_audio {
            return;
        }
        run.accepting_text = false;
        self.failure = Some("صدایی از میکروفون دریافت نشد.".to_string());
        self.stop_dictation(true);
    }

    fn poll(&mut self) -> Task<Message> {
        self.pulse = self.pulse.wrapping_add(1);

        // Audio callback -> level meter + recognition worker.
        while let Ok(chunk) = self.audio_rx.try_recv() {
            let level = microphone_level(&chunk);
            if let Some(run) = self.run.as_mut() {
                if !run.finishing {
                    run.received_audio = true;
                    self.level_target = self.level_target.max(level);
                }
            }
            if let Some(run) = self.run.as_ref() {
                if !run.finishing && run.accepting_text {
                    let _ = self.recognition.commands.send(RecognitionCommand::Push {
                        id: run.id,
                        samples: chunk,
                    });
                }
            }
        }
        self.level += (self.level_target - self.level) * 0.4;
        self.level_target *= 0.86;
        if self.level < 0.002 {
            self.level = 0.0;
        }

        while let Ok(event) = self.recognition.events.try_recv() {
            self.handle_recognition(event);
        }
        while let Ok(event) = self.input.events.try_recv() {
            self.handle_input(event);
        }
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            self.handle_hotkey(event.id(), event.state());
        }
        for action in tray::poll_actions() {
            if matches!(action, TrayAction::Quit) {
                self.shutdown();
                return iced::exit();
            }
            self.handle_tray_action(action);
        }

        if let Some(run) = self.run.as_ref() {
            if !run.finishing && !run.received_audio && run.started.elapsed() >= NO_AUDIO_TIMEOUT {
                self.abort_without_audio();
            }
        }
        if self
            .notice_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.notice = None;
            self.notice_until = None;
        }
        if self.control_placements_left > 0
            && Instant::now() >= self.control_place_next
            && let Some(id) = self.control_id
        {
            self.control_placements_left -= 1;
            self.control_place_next = Instant::now() + Duration::from_millis(250);
            return self.place_control(id);
        }
        Task::none()
    }

    fn place_control(&self, id: window::Id) -> Task<Message> {
        window::run(id, |window| {
            if let Ok(handle) = window.window_handle() {
                crate::platform::place_control_window(handle.as_raw());
            }
        })
        .map(|_| Message::Noop)
    }

    fn handle_hotkey(&mut self, id: u32, state: HotKeyState) {
        if self.registered_hotkey.map(|hotkey| hotkey.id()) != Some(id) {
            return;
        }
        match state {
            HotKeyState::Pressed => self.begin_dictation(Trigger::Hotkey),
            HotKeyState::Released => {
                let from_hotkey = self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.trigger == Trigger::Hotkey && !run.finishing);
                if from_hotkey {
                    self.stop_dictation(false);
                }
            }
        }
    }

    fn handle_tray_action(&mut self, action: TrayAction) {
        match action {
            TrayAction::ShowHistory => {
                let _ = self.show_history();
            }
            TrayAction::ToggleDictation => {
                if self.run.is_some() {
                    self.stop_dictation(false);
                } else {
                    self.begin_dictation(Trigger::Tray);
                }
            }
            TrayAction::SetLanguage(mode) => self.choose_language(mode),
            TrayAction::ToggleLiveTyping => {
                let effective = self.config.live_typing && self.config.hotkey == HotkeyChoice::F8;
                self.set_live_typing(!effective);
            }
            TrayAction::Quit => {}
        }
    }

    fn handle_recognition(&mut self, event: RecognitionEvent) {
        match event {
            RecognitionEvent::Ready => {
                self.models_ready = true;
                self.models_failed = None;
                if self.run.is_none() {
                    self.failure = None;
                }
            }
            RecognitionEvent::Error { id: None, message } => {
                self.models_ready = false;
                self.models_failed = Some(message.clone());
                if self.run.is_none() {
                    self.failure = Some(message);
                }
            }
            RecognitionEvent::Error {
                id: Some(id),
                message,
            } => {
                let matches = self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.id == id && !run.finishing);
                if matches {
                    self.failure = Some(message);
                    if let Some(run) = self.run.as_mut() {
                        run.accepting_text = false;
                    }
                    self.stop_dictation(true);
                }
            }
            RecognitionEvent::Language { id, language } => {
                let matches = self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.id == id && !run.finishing);
                if matches {
                    if let Some(run) = self.run.as_mut() {
                        run.detected = Some(language);
                    }
                    if let Some(draft) = self.draft.as_mut() {
                        draft.language = Some(language);
                    }
                }
            }
            RecognitionEvent::Transcript {
                id,
                text,
                committed,
            } => {
                let Some(run) = self.run.as_mut() else {
                    return;
                };
                if run.id != id || run.finishing || !run.accepting_text {
                    return;
                }
                if let Some(draft) = self.draft.as_mut() {
                    draft.text = text;
                    if run.detected.is_some() {
                        draft.language = run.detected;
                    }
                }
                if run.live_enabled
                    && !run.live_failed
                    && !committed.is_empty()
                    && committed != run.last_live_text
                    && run.last_live_sent.elapsed() >= LIVE_INTERVAL
                {
                    let _ = self.input.commands.send(InputCommand::Live {
                        id,
                        target: run.target,
                        allow_blind: run.allow_blind,
                        text: committed.clone(),
                    });
                    run.last_live_text = committed;
                    run.last_live_sent = Instant::now();
                }
            }
            RecognitionEvent::Finished { id, text, language } => {
                self.handle_recognized_finished(id, text, language);
            }
        }
    }

    fn handle_recognized_finished(
        &mut self,
        id: Uuid,
        text: Option<String>,
        language: Option<SpeechLanguage>,
    ) {
        let Some(run) = self.run.as_ref() else {
            return;
        };
        if run.id != id || !run.finishing {
            return;
        }
        let accepting = run.accepting_text;
        let target = run.target;
        let allow_blind = run.allow_blind;
        let received_audio = run.received_audio;
        let language = language.or(run.detected);

        if !accepting {
            self.draft = None;
            self.run = None;
            self.refresh_tray();
            return;
        }

        match text {
            Some(text) if !text.trim().is_empty() => {
                let entry = Entry {
                    id,
                    date: config::now_rfc3339(),
                    text: text.clone(),
                    language: language.map(|language| language.code().to_string()),
                };
                self.history.insert(0, entry);
                match config::save_history(&self.history) {
                    Ok(()) => {}
                    Err(_) => {
                        self.failure = Some("ذخیرهٔ تاریخچه روی دیسک ممکن نشد.".to_string());
                    }
                }
                self.draft = None;
                if let Some(run) = self.run.as_mut() {
                    run.inserting = true;
                }
                let restore_clipboard = self.config.restore_clipboard;
                let _ = self.input.commands.send(InputCommand::Finish {
                    id,
                    target,
                    allow_blind,
                    text,
                    restore_clipboard,
                });
            }
            other => {
                self.draft = None;
                if received_audio && other.is_some() {
                    self.failure = Some("گفتاری تشخیص داده نشد.".to_string());
                }
                // Clean up any committed live prefix that was typed.
                let _ = self.input.commands.send(InputCommand::Finish {
                    id,
                    target,
                    allow_blind,
                    text: String::new(),
                    restore_clipboard: false,
                });
                self.run = None;
                self.refresh_tray();
            }
        }
    }

    fn handle_input(&mut self, event: InputEvent) {
        match event {
            InputEvent::LiveFailed { id, message } => {
                let matches = self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.id == id && !run.finishing);
                if matches {
                    if let Some(run) = self.run.as_mut() {
                        run.live_failed = true;
                    }
                    self.set_notice(message, 5.0);
                }
            }
            InputEvent::Finished { id, outcome } => {
                let Some(run) = self.run.as_ref() else {
                    return;
                };
                if run.id != id || !run.inserting {
                    return;
                }
                self.run = None;
                self.refresh_tray();
                match outcome {
                    FinishOutcome::Inserted => {}
                    FinishOutcome::NoTarget => {
                        self.set_notice(
                            "فیلد متنی فعالی پیدا نشد؛ متن در تاریخچه و کلیپ‌بورد ذخیره شد.",
                            7.0,
                        );
                    }
                    FinishOutcome::Failed(message) => {
                        self.failure = Some(format!("{message} متن در تاریخچه ذخیره شد."));
                    }
                }
            }
        }
    }

    fn shutdown(&mut self) {
        self.microphone.stop();
        if let Some(run) = self.run.take() {
            let _ = self.recognition.commands.send(RecognitionCommand::End {
                id: run.id,
                discard: true,
            });
        }
    }

    // ------------------------------------------------------------------
    // Settings / tray / hotkey
    // ------------------------------------------------------------------

    fn save_config(&mut self) {
        if self.config.save().is_err() {
            self.set_notice("ذخیرهٔ تنظیمات ممکن نشد.", 4.0);
        }
    }

    fn choose_language(&mut self, mode: LanguageMode) {
        if self.run.is_some() || self.config.language == mode {
            return;
        }
        self.config.language = mode;
        self.save_config();
        self.models_ready = false;
        self.models_failed = None;
        self.failure = None;
        let _ = self
            .recognition
            .commands
            .send(RecognitionCommand::Prewarm(mode));
        self.refresh_tray();
    }

    fn set_live_typing(&mut self, value: bool) {
        if value && self.config.hotkey != HotkeyChoice::F8 {
            self.set_notice(
                "تایپ زنده فقط با کلید نگه‌داشتنی F8 کار می‌کند؛ ابتدا F8 را انتخاب کنید.",
                5.0,
            );
            self.refresh_tray();
            return;
        }
        self.config.live_typing = value;
        self.save_config();
        self.refresh_tray();
    }

    fn choose_hotkey(&mut self, choice: HotkeyChoice) {
        if self.config.hotkey == choice {
            return;
        }
        self.config.hotkey = choice;
        self.save_config();
        self.install_hotkey();
        self.refresh_tray();
    }

    fn install_hotkey(&mut self) {
        if let Some(manager) = self.hotkey_manager.take() {
            if let Some(old) = self.registered_hotkey.take() {
                let _ = manager.unregister(old);
            }
            drop(manager);
        }
        self.registered_hotkey = None;
        self.hotkey_error = None;
        if crate::platform::is_wayland_session() {
            // global-hotkey only supports X11. Do not let its worker fail
            // silently and leave the settings panel claiming F8 is active.
            self.hotkey_error = Some(
                "در Wayland میان‌بر سراسری در دسترس نیست؛ از منوی tray یا دکمهٔ «شروع دیکته» استفاده کنید."
                    .to_string(),
            );
            return;
        }
        let manager = match GlobalHotKeyManager::new() {
            Ok(manager) => manager,
            Err(error) => {
                self.hotkey_error = Some(format!(
                    "ثبت کلید میان‌بر {} ممکن نشد ({error})؛ از کنترل شناور استفاده کنید.",
                    self.config.hotkey.label()
                ));
                return;
            }
        };
        let hotkey = self.config.hotkey.hotkey();
        match manager.register(hotkey) {
            Ok(()) => {
                self.registered_hotkey = Some(hotkey);
                self.hotkey_error = None;
            }
            Err(error) => {
                self.hotkey_error = Some(format!(
                    "کلید میان‌بر {} در دسترس نیست ({error})؛ از کنترل شناور استفاده کنید.",
                    self.config.hotkey.label()
                ));
            }
        }
        self.hotkey_manager = Some(manager);
    }

    fn refresh_tray(&self) {
        if let Some(tray) = self.tray.as_ref() {
            tray.sync(&self.config, self.run.is_some());
        }
    }

    fn show_history(&mut self) -> Task<Message> {
        if let Some(id) = self.history_id {
            return window::gain_focus(id);
        }
        let (id, open) = window::open(history_settings(self.window_icon.clone()));
        self.history_id = Some(id);
        open.map(Message::HistoryOpened)
    }

    fn set_notice(&mut self, message: impl Into<String>, seconds: f32) {
        self.notice = Some(message.into());
        self.notice_until = Some(Instant::now() + Duration::from_secs_f32(seconds));
    }

    fn active_notice(&self) -> Option<&str> {
        // `poll` clears expired notices; this guard keeps the view consistent
        // if a render happens between expiry and the next poll tick.
        if self
            .notice_until
            .is_some_and(|until| Instant::now() >= until)
        {
            None
        } else {
            self.notice.as_deref()
        }
    }

    // ------------------------------------------------------------------
    // View helpers
    // ------------------------------------------------------------------

    fn effective_live_typing(&self) -> bool {
        self.config.live_typing && self.config.hotkey == HotkeyChoice::F8
    }

    fn status(&self) -> (String, Color) {
        if let Some(run) = self.run.as_ref() {
            if run.inserting {
                return ("در حال نوشتن متن…".to_string(), WARN);
            }
            if run.finishing {
                return ("در حال تکمیل متن…".to_string(), WARN);
            }
            if let Some(language) = run.detected {
                return (format!("در حال دیکته به {}", language.title()), DANGER);
            }
            if self.config.language == LanguageMode::Auto {
                return ("در حال تشخیص زبان…".to_string(), DANGER);
            }
            return (
                format!("در حال دیکته به {}", self.config.language.title()),
                DANGER,
            );
        }
        if let Some(failure) = self.failure.as_ref() {
            return (failure.clone(), DANGER);
        }
        if let Some(failure) = self.models_failed.as_ref() {
            return (failure.clone(), DANGER);
        }
        if let Some(error) = self.hotkey_error.as_ref() {
            return (error.clone(), WARN);
        }
        if !self.models_ready {
            return ("در حال آماده‌سازی مدل‌های آفلاین…".to_string(), WARN);
        }
        if let Some(notice) = self.active_notice() {
            return (notice.to_string(), ACCENT);
        }
        if self.config.language == LanguageMode::Auto {
            (
                "آمادهٔ دیکته — تشخیص خودکار فارسی و English".to_string(),
                SUCCESS,
            )
        } else {
            (
                format!("آمادهٔ دیکته به {}", self.config.language.title()),
                SUCCESS,
            )
        }
    }

    fn control_hint(&self) -> String {
        if let Some(run) = self.run.as_ref() {
            if run.inserting {
                return "متن در فیلد فعال نوشته می‌شود".to_string();
            }
            if run.finishing {
                return "لحظه‌ای صبر کنید…".to_string();
            }
            if let Some(language) = run.detected {
                return format!("در حال دیکته به {}", language.title());
            }
            if self.config.language == LanguageMode::Auto {
                return "در حال تشخیص زبان…".to_string();
            }
            return format!("در حال دیکته به {}", self.config.language.title());
        }
        if let Some(failure) = self.failure.as_ref() {
            return truncate(failure, 46);
        }
        if self.hotkey_error.is_some() {
            return "شروع از منوی tray یا دکمهٔ روبه‌رو".to_string();
        }
        format!("یا {} را نگه دارید", self.config.hotkey.label())
    }

    // ------------------------------------------------------------------
    // Main history window
    // ------------------------------------------------------------------

    fn history_view(&self) -> Element<'_, Message> {
        let (status_text, status_color) = self.status();
        let recording = self
            .run
            .as_ref()
            .is_some_and(|run| !run.finishing && !run.inserting);

        let header = container(
            row![
                image(icon::header_handle())
                    .width(46)
                    .height(46)
                    .content_fit(iced::ContentFit::Contain),
                column![
                    text("تاریخچهٔ دیکته")
                        .font(font_bold())
                        .size(25)
                        .color(SILVER),
                    text("AVA · دیکتهٔ آفلاین فارسی و English")
                        .font(font_regular())
                        .size(13)
                        .color(MUTED),
                ]
                .spacing(2),
                space().width(Fill),
                button(
                    text(if self.settings_open {
                        "بستن تنظیمات"
                    } else {
                        "تنظیمات"
                    })
                    .font(font_regular())
                    .size(13)
                    .color(SILVER)
                )
                .padding([8, 16])
                .on_press(Message::ToggleSettings)
                .style(raised_button()),
            ]
            .align_y(Alignment::Center)
            .spacing(13),
        )
        .padding(Padding {
            top: 16.0,
            right: 22.0,
            bottom: 16.0,
            left: 22.0,
        })
        .width(Fill);

        let mut body = column![header, divider()].spacing(0);

        if self.settings_open {
            body = body.push(self.settings_panel());
        }

        body = body.push(
            container(
                row![
                    status_dot(status_color, recording, self.pulse),
                    text(status_text).font(font_regular()).size(13.5).color(
                        if status_color == DANGER {
                            SILVER
                        } else {
                            status_color
                        }
                    ),
                    space().width(Fill),
                    text(format!("نگه‌داشتنی: {}", self.config.hotkey.label()))
                        .font(font_regular())
                        .size(12)
                        .color(MUTED),
                ]
                .align_y(Alignment::Center)
                .spacing(9),
            )
            .padding([10, 14])
            .width(Fill)
            .style(status_bar),
        );

        if self.draft.is_some() {
            body = body.push(container(self.draft_view()).padding(Padding {
                top: 14.0,
                right: 22.0,
                bottom: 0.0,
                left: 22.0,
            }));
        }

        let content: Element<'_, Message> = if self.history.is_empty() && self.draft.is_none() {
            container(
                container(
                    column![
                        image(icon::large_handle())
                            .width(86)
                            .height(86)
                            .content_fit(iced::ContentFit::Contain),
                        text("هنوز دیکته‌ای ندارید")
                            .font(font_bold())
                            .size(19)
                            .color(SILVER),
                        text(format!(
                            "داخل هر فیلد متنی، {} را نگه دارید و صحبت کنید؛ یا روی «شروع دیکته» در کنترل شناور کلیک کنید.",
                            self.config.hotkey.label()
                        ))
                        .font(font_regular())
                        .size(14)
                        .color(MUTED)
                        .align_x(text::Alignment::Center)
                        .width(Fill),
                        text("AVA کاملاً آفلاین است؛ صدا و متن‌ها از این دستگاه خارج نمی‌شوند.")
                            .font(font_regular())
                            .size(13)
                            .color(MUTED)
                            .align_x(text::Alignment::Center)
                            .width(Fill),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .max_width(520),
            )
            .padding(28)
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else {
            let mut list = column![].spacing(10).width(Fill);
            for entry in &self.history {
                list = list.push(Self::entry_card(entry));
            }
            scrollable(container(list).padding(Padding {
                top: 16.0,
                right: 22.0,
                bottom: 22.0,
                left: 22.0,
            }))
            .height(Fill)
            .width(Fill)
            .into()
        };

        body = body.push(container(content).height(Fill).width(Fill));

        container(body.height(Fill))
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(BG.into()),
                text_color: Some(SILVER),
                ..container::Style::default()
            })
            .into()
    }

    fn settings_panel(&self) -> Element<'_, Message> {
        let language_chips = row![
            chip(
                "تشخیص خودکار",
                self.config.language == LanguageMode::Auto,
                Message::ChooseLanguage(LanguageMode::Auto),
                self.run.is_some(),
            ),
            chip(
                "فارسی",
                self.config.language == LanguageMode::Persian,
                Message::ChooseLanguage(LanguageMode::Persian),
                self.run.is_some(),
            ),
            chip(
                "English",
                self.config.language == LanguageMode::English,
                Message::ChooseLanguage(LanguageMode::English),
                self.run.is_some(),
            ),
        ]
        .spacing(8);

        let hotkey_chips = row![
            chip(
                HotkeyChoice::F8.label(),
                self.config.hotkey == HotkeyChoice::F8,
                Message::ChooseHotkey(HotkeyChoice::F8),
                self.run.is_some(),
            ),
            chip(
                HotkeyChoice::CtrlAltSpace.label(),
                self.config.hotkey == HotkeyChoice::CtrlAltSpace,
                Message::ChooseHotkey(HotkeyChoice::CtrlAltSpace),
                self.run.is_some(),
            ),
            chip(
                HotkeyChoice::CtrlShiftSpace.label(),
                self.config.hotkey == HotkeyChoice::CtrlShiftSpace,
                Message::ChooseHotkey(HotkeyChoice::CtrlShiftSpace),
                self.run.is_some(),
            ),
            chip(
                HotkeyChoice::CtrlAltD.label(),
                self.config.hotkey == HotkeyChoice::CtrlAltD,
                Message::ChooseHotkey(HotkeyChoice::CtrlAltD),
                self.run.is_some(),
            ),
        ]
        .spacing(8);

        let live_effective = self.effective_live_typing();
        let live_note = if self.config.hotkey == HotkeyChoice::F8 {
            "متنِ جمله‌های قطعی‌شده همان‌طور که صحبت می‌کنید در فیلد فعال تایپ می‌شود."
        } else {
            "تایپ زنده فقط با کلید F8 ممکن است؛ با کلیدهای ترکیبی متن پس از رها کردن کلید چسبانده می‌شود."
        };

        let live_toggle: Option<fn(bool) -> Message> = if self.config.hotkey == HotkeyChoice::F8 {
            Some(Message::ToggleLiveTyping)
        } else {
            None
        };
        let toggles = column![
            row![
                toggler(live_effective)
                    .on_toggle_maybe(live_toggle)
                    .size(20)
                    .style(toggler_style()),
                column![
                    text("تایپ زنده هنگام صحبت")
                        .font(font_regular())
                        .size(14)
                        .color(SILVER),
                    text(live_note).font(font_regular()).size(12).color(MUTED),
                ]
                .spacing(2)
                .width(Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                toggler(self.config.restore_clipboard)
                    .on_toggle(Message::ToggleRestoreClipboard)
                    .size(20)
                    .style(toggler_style()),
                column![
                    text("بازگرداندن متن قبلی کلیپ‌بورد")
                        .font(font_regular())
                        .size(14)
                        .color(SILVER),
                    text("پس از چسباندن موفق، متن سادهٔ قبلی کلیپ‌بورد برگردانده می‌شود.")
                        .font(font_regular())
                        .size(12)
                        .color(MUTED),
                ]
                .spacing(2)
                .width(Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(12);

        let quit_button = button(
            text("خروج از AVA")
                .font(font_regular())
                .size(12)
                .color(MUTED),
        )
        .padding([6, 12])
        .on_press(Message::Quit)
        .style(ghost_button());
        let clear_area: Element<'_, Message> = if self.confirm_clear {
            row![
                quit_button,
                space().width(Fill),
                text("همهٔ دیکته‌های ذخیره‌شده پاک شوند؟")
                    .font(font_regular())
                    .size(13)
                    .color(WARN),
                space().width(Fill),
                button(text("بله، پاک کن").font(font_regular()).size(12).color(BG))
                    .padding([6, 12])
                    .on_press(Message::ConfirmClearHistory)
                    .style(danger_button()),
                button(text("انصراف").font(font_regular()).size(12).color(SILVER))
                    .padding([6, 12])
                    .on_press(Message::CancelClearHistory)
                    .style(raised_button()),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![
                quit_button,
                space().width(Fill),
                button(
                    text("پاک کردن تاریخچه")
                        .font(font_regular())
                        .size(12)
                        .color(MUTED)
                )
                .padding([6, 12])
                .on_press_maybe((!self.history.is_empty()).then_some(Message::RequestClearHistory))
                .style(ghost_button()),
            ]
            .into()
        };

        container(
            column![
                row![
                    text("زبان دیکته")
                        .font(font_regular())
                        .size(13)
                        .color(MUTED),
                    space().width(Fill),
                    language_chips,
                ]
                .align_y(Alignment::Center),
                row![
                    text("کلید نگه‌داشتنی")
                        .font(font_regular())
                        .size(13)
                        .color(MUTED),
                    space().width(Fill),
                    hotkey_chips,
                ]
                .align_y(Alignment::Center),
                divider(),
                toggles,
                divider(),
                clear_area,
            ]
            .spacing(12),
        )
        .padding(Padding {
            top: 14.0,
            right: 18.0,
            bottom: 14.0,
            left: 18.0,
        })
        .width(Fill)
        .style(settings_card)
        .into()
    }

    fn draft_view(&self) -> Element<'_, Message> {
        let Some(draft) = self.draft.as_ref() else {
            return space().into();
        };
        let alignment = language_alignment(draft.language);
        let title = if draft.finishing {
            "در حال تکمیل متن…"
        } else if draft.text.is_empty() {
            "در حال شنیدن…"
        } else {
            "متن زنده"
        };
        let text_el: Element<'_, Message> = if draft.text.is_empty() {
            text("صحبت کنید…")
                .font(font_regular())
                .size(15)
                .color(MUTED)
                .width(Fill)
                .into()
        } else {
            text(&draft.text)
                .font(font_regular())
                .size(16)
                .line_height(1.65)
                .color(SILVER)
                .width(Fill)
                .align_x(alignment)
                .into()
        };
        container(
            column![
                row![
                    text(title).font(font_regular()).size(12).color(MUTED),
                    space().width(Fill),
                    waveform(self.level, self.pulse, !draft.finishing, ACCENT),
                ]
                .align_y(Alignment::Center)
                .spacing(10),
                text_el,
            ]
            .spacing(8)
            .width(Fill),
        )
        .padding([13, 16])
        .width(Fill)
        .style(surface_card)
        .into()
    }

    fn entry_card<'a>(entry: &'a Entry) -> Element<'a, Message> {
        let language = entry
            .language
            .as_deref()
            .and_then(SpeechLanguage::from_code);
        let badge = language.map(SpeechLanguage::title).unwrap_or("—");
        let alignment = language_alignment(language);
        container(
            column![
                row![
                    text(entry.display_date())
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(MUTED),
                    container(text(badge).font(font_regular()).size(11.5).color(MUTED))
                        .padding([3, 8])
                        .style(pill),
                    space().width(Fill),
                    button(text("کپی").font(font_regular()).size(12).color(SILVER))
                        .padding([5, 11])
                        .on_press(Message::CopyEntry(entry.id))
                        .style(ghost_button()),
                ]
                .align_y(Alignment::Center)
                .spacing(8),
                text(&entry.text)
                    .font(font_regular())
                    .size(16)
                    .line_height(1.65)
                    .color(SILVER)
                    .width(Fill)
                    .align_x(alignment),
            ]
            .spacing(8)
            .width(Fill),
        )
        .padding([12, 15])
        .width(Fill)
        .style(surface_card)
        .into()
    }

    // ------------------------------------------------------------------
    // Floating control window
    // ------------------------------------------------------------------

    fn control_view(&self) -> Element<'_, Message> {
        let active = self
            .run
            .as_ref()
            .is_some_and(|run| !run.finishing && !run.inserting);

        let inner: Element<'_, Message> = if active {
            let hint = self.control_hint();
            row![
                button(text("لغو").font(font_regular()).size(14).color(SILVER))
                    .padding([10, 18])
                    .on_press(Message::ControlCancel)
                    .style(raised_button()),
                column![
                    text(hint)
                        .font(font_bold())
                        .size(14.5)
                        .color(SILVER)
                        .width(Fill)
                        .align_x(text::Alignment::Center),
                    waveform(self.level, self.pulse, true, DANGER),
                ]
                .spacing(6)
                .width(Fill)
                .align_x(Alignment::Center),
                button(text("پایان").font(font_bold()).size(14).color(BG))
                    .padding([10, 20])
                    .on_press(Message::ControlFinish)
                    .style(success_button()),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        } else if let Some(run) = self.run.as_ref() {
            let hint = if run.inserting {
                "در حال نوشتن متن در فیلد فعال…"
            } else {
                "در حال تکمیل متن…"
            };
            column![
                text(hint)
                    .font(font_bold())
                    .size(14.5)
                    .color(SILVER)
                    .width(Fill)
                    .align_x(text::Alignment::Center),
                waveform(self.level, self.pulse, false, WARN),
            ]
            .spacing(8)
            .width(Fill)
            .align_x(Alignment::Center)
            .into()
        } else {
            let hint = self.control_hint();
            let hint_color = if self.failure.is_some() {
                DANGER
            } else {
                MUTED
            };
            row![
                button(text("شروع دیکته").font(font_bold()).size(14.5).color(BG))
                    .padding([11, 22])
                    .on_press(Message::ControlStart)
                    .style(accent_button()),
                column![
                    text("دیکتهٔ آفلاین AVA")
                        .font(font_bold())
                        .size(14)
                        .color(SILVER),
                    text(hint).font(font_regular()).size(12).color(hint_color),
                ]
                .spacing(2)
                .width(Fill),
                button(
                    text("تاریخچه")
                        .font(font_regular())
                        .size(12.5)
                        .color(SILVER)
                )
                .padding([8, 13])
                .on_press(Message::ShowHistory)
                .style(raised_button()),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        container(
            container(inner)
                .padding([14, 18])
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::Center)
                .style(floating_panel),
        )
        .padding(6)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            background: Some(CLEAR.into()),
            ..container::Style::default()
        })
        .into()
    }

    fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        if Some(window_id) == self.control_id {
            self.control_view()
        } else if Some(window_id) == self.history_id {
            self.history_view()
        } else {
            container(space())
                .width(Fill)
                .height(Fill)
                .style(|_| container::Style {
                    background: Some(BG.into()),
                    ..container::Style::default()
                })
                .into()
        }
    }
}

// ----------------------------------------------------------------------
// Window settings
// ----------------------------------------------------------------------

fn history_settings(icon: Option<window::Icon>) -> window::Settings {
    window::Settings {
        size: Size::new(HISTORY_WIDTH, HISTORY_HEIGHT),
        position: window::Position::Centered,
        min_size: Some(Size::new(480.0, 430.0)),
        resizable: true,
        decorations: true,
        transparent: false,
        icon,
        platform_specific: window_platform("local.tinyasr.ava", false),
        ..window::Settings::default()
    }
}

fn control_settings(icon: Option<window::Icon>) -> window::Settings {
    window::Settings {
        size: Size::new(CONTROL_WIDTH, CONTROL_HEIGHT),
        position: window::Position::SpecificWith(|window_size, monitor_size| {
            let x = ((monitor_size.width - window_size.width) / 2.0).max(0.0);
            let y = (monitor_size.height - window_size.height - 30.0).max(0.0);
            Point::new(x, y)
        }),
        min_size: Some(Size::new(CONTROL_WIDTH, CONTROL_HEIGHT)),
        max_size: Some(Size::new(CONTROL_WIDTH, CONTROL_HEIGHT)),
        resizable: false,
        minimizable: false,
        decorations: false,
        transparent: true,
        level: window::Level::AlwaysOnTop,
        icon,
        exit_on_close_request: true,
        platform_specific: window_platform("local.tinyasr.ava.control", true),
        ..window::Settings::default()
    }
}

fn window_platform(
    application_id: &str,
    floating_control: bool,
) -> window::settings::PlatformSpecific {
    #[cfg(target_os = "linux")]
    {
        let _ = floating_control;
        window::settings::PlatformSpecific {
            application_id: application_id.to_string(),
            override_redirect: false,
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = application_id;
        window::settings::PlatformSpecific {
            // The floating control belongs on the desktop, not in the taskbar
            // or Alt+Tab list; the history window is a normal application window.
            skip_taskbar: floating_control,
            ..window::settings::PlatformSpecific::default()
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (application_id, floating_control);
        window::settings::PlatformSpecific::default()
    }
}

// ----------------------------------------------------------------------
// Styling and small widgets
// ----------------------------------------------------------------------

fn mix(from: Color, to: Color, amount: f32) -> Color {
    Color {
        r: from.r + (to.r - from.r) * amount,
        g: from.g + (to.g - from.g) * amount,
        b: from.b + (to.b - from.b) * amount,
        a: from.a + (to.a - from.a) * amount,
    }
}

fn language_alignment(language: Option<SpeechLanguage>) -> text::Alignment {
    match language {
        Some(SpeechLanguage::Persian) => text::Alignment::Right,
        Some(SpeechLanguage::English) => text::Alignment::Left,
        None => text::Alignment::Default,
    }
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut short: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        short.push('…');
        short
    }
}

fn divider() -> Element<'static, Message> {
    container(space())
        .width(Fill)
        .height(1)
        .style(|_| container::Style {
            background: Some(BORDER.into()),
            ..container::Style::default()
        })
        .into()
}

fn chip(
    label: &'static str,
    active: bool,
    message: Message,
    disabled: bool,
) -> Element<'static, Message> {
    let (background, foreground) = if active {
        (ACCENT, BG)
    } else {
        (RAISED, SILVER)
    };
    button(
        text(label)
            .font(font_regular())
            .size(12.5)
            .color(if disabled && !active {
                MUTED
            } else {
                foreground
            }),
    )
    .padding([6, 13])
    .on_press_maybe((!disabled).then_some(message))
    .style(rounded_button(background, foreground))
    .into()
}

fn waveform(level: f32, pulse: u64, active: bool, color: Color) -> Element<'static, Message> {
    let mut bars = row![].spacing(3).align_y(Alignment::Center);
    let energy = if active {
        (0.18 + level * 0.82).clamp(0.0, 1.0)
    } else {
        0.10
    };
    for index in 0..15 {
        let phase = pulse as f32 * 0.33 + index as f32 * 0.85;
        let wobble = (phase.sin() * 0.5 + 0.5) * (phase * 0.61 + 1.3).cos().abs();
        let factor = if active {
            (0.35 + 0.65 * wobble) * (0.3 + 0.7 * energy)
        } else {
            0.3
        };
        let height = 5.0 + 23.0 * factor;
        let alpha = if active {
            0.55 + 0.45 * (factor.min(1.0))
        } else {
            0.35
        };
        bars = bars.push(
            container(space())
                .width(3)
                .height(Length::Fixed(height))
                .style(move |_| container::Style {
                    background: Some(Color { a: alpha, ..color }.into()),
                    border: Border {
                        radius: 2.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        );
    }
    bars.into()
}

fn status_dot(color: Color, recording: bool, pulse: u64) -> Element<'static, Message> {
    let alpha = if recording {
        let phase = (pulse as f32 * 0.28).sin() * 0.5 + 0.5;
        0.45 + 0.55 * phase
    } else {
        1.0
    };
    container(space())
        .width(8)
        .height(8)
        .style(move |_| container::Style {
            background: Some(Color { a: alpha, ..color }.into()),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn rounded_button(
    background: Color,
    foreground: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Active => background,
            button::Status::Hovered => mix(background, Color::WHITE, 0.10),
            button::Status::Pressed => mix(background, Color::BLACK, 0.14),
            button::Status::Disabled => mix(background, BG, 0.45),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: foreground,
            border: Border {
                radius: 10.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn accent_button() -> impl Fn(&Theme, button::Status) -> button::Style {
    rounded_button(ACCENT, BG)
}

fn success_button() -> impl Fn(&Theme, button::Status) -> button::Style {
    rounded_button(SUCCESS, BG)
}

fn danger_button() -> impl Fn(&Theme, button::Status) -> button::Style {
    rounded_button(DANGER, BG)
}

fn raised_button() -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Active => RAISED,
            button::Status::Hovered => mix(RAISED, Color::WHITE, 0.08),
            button::Status::Pressed => mix(RAISED, Color::BLACK, 0.12),
            button::Status::Disabled => SURFACE,
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if status == button::Status::Disabled {
                MUTED
            } else {
                SILVER
            },
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: BORDER,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn ghost_button() -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(RAISED.into()),
            button::Status::Pressed => Some(mix(RAISED, Color::BLACK, 0.12).into()),
            _ => None,
        };
        button::Style {
            background: bg,
            text_color: if status == button::Status::Disabled {
                MUTED
            } else {
                SILVER
            },
            border: Border {
                radius: 9.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn toggler_style() -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_theme, status| {
        let (checked, hovered, disabled) = match status {
            toggler::Status::Active { is_toggled } => (is_toggled, false, false),
            toggler::Status::Hovered { is_toggled } => (is_toggled, true, false),
            toggler::Status::Disabled { is_toggled } => (is_toggled, false, true),
        };
        let background = if disabled {
            mix(RAISED, BG, 0.5)
        } else if checked {
            if hovered {
                mix(ACCENT, Color::WHITE, 0.12)
            } else {
                ACCENT
            }
        } else if hovered {
            mix(RAISED, Color::WHITE, 0.12)
        } else {
            RAISED
        };
        toggler::Style {
            background: background.into(),
            background_border_width: 0.0,
            background_border_color: CLEAR,
            foreground: (if checked { Color::WHITE } else { MUTED }).into(),
            foreground_border_width: 0.0,
            foreground_border_color: CLEAR,
            text_color: Some(SILVER),
            border_radius: None,
            padding_ratio: 0.0,
        }
    }
}

fn surface_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: Color { a: 0.65, ..BORDER },
            width: 1.0,
            radius: 13.0.into(),
        },
        ..container::Style::default()
    }
}

fn settings_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color { a: 0.5, ..SURFACE }.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 13.0.into(),
        },
        ..container::Style::default()
    }
}

fn status_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 11.0.into(),
        },
        ..container::Style::default()
    }
}

fn pill(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: Border {
            radius: 8.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

fn floating_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color { a: 0.97, ..SURFACE }.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 21.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        ..container::Style::default()
    }
}
