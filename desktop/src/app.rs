//! AVA desktop application: daemon state, dictation flow, and Iced views.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use iced::theme;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, text, toggler,
};
use iced::{
    Alignment, Border, Color, Element, Fill, Font, Length, Padding, Point, Rectangle, Renderer,
    Shadow, Size, Subscription, Task, Theme, mouse, window,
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

/// Visual states of the compact floating control, mirroring the macOS
/// ListeningFeedback panel: tiny idle dash, hover mic button, recording pill
/// with cancel/waveform/finish, small finishing pill, and problem message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlMode {
    Idle,
    Hover,
    Recording,
    Finishing,
    Problem,
}

fn control_window_size(mode: ControlMode) -> Size {
    match mode {
        ControlMode::Idle => Size::new(64.0, 20.0),
        ControlMode::Hover => Size::new(72.0, 42.0),
        ControlMode::Recording => Size::new(196.0, 48.0),
        ControlMode::Finishing => Size::new(72.0, 40.0),
        ControlMode::Problem => Size::new(360.0, 50.0),
    }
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
    ControlHover(bool),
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
    /// After opening, resizing or changing state the window may not be mapped
    /// yet; retry placement a few times over the following second. A periodic
    /// re-placement also keeps the X11 override-redirect panel above windows
    /// and re-asserts topmost on Windows.
    control_mode: ControlMode,
    control_hovered: bool,
    control_placements_left: u8,
    control_place_next: Instant,
    control_raise_next: Instant,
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
            control_mode: ControlMode::Idle,
            control_hovered: false,
            control_placements_left: 0,
            control_place_next: Instant::now(),
            control_raise_next: Instant::now(),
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
                self.control_mode = self.desired_control_mode();
                self.control_placements_left = 8;
                self.control_place_next = Instant::now();
                self.control_raise_next = Instant::now();
                Task::batch([
                    window::resize(id, control_window_size(self.control_mode))
                        .map(|_: ()| Message::Noop),
                    self.place_control(id),
                ])
            }
            Message::WindowClosed(id) => {
                if Some(id) == self.history_id {
                    self.history_id = None;
                }
                if Some(id) == self.control_id {
                    self.control_id = None;
                    self.control_placements_left = 0;
                    self.control_hovered = false;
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
            Message::ControlHover(hovered) => {
                self.control_hovered = hovered;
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
        // Hotkey/tray dictation keeps the editor focused. On X11 the floating
        // control is an override-redirect window, so clicking it also leaves
        // focus in the editor and we may type directly even when window
        // tracking failed. Windows and Wayland controls take focus, so click
        // dictation there needs a successful explicit focus restore first.
        let allow_blind =
            trigger != Trigger::Control || crate::platform::control_is_nonactivating();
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
        self.sync_control_window()
    }

    fn desired_control_mode(&self) -> ControlMode {
        if let Some(run) = self.run.as_ref() {
            if run.finishing || run.inserting {
                ControlMode::Finishing
            } else {
                ControlMode::Recording
            }
        } else if self.failure.is_some() {
            ControlMode::Problem
        } else if self.control_hovered {
            ControlMode::Hover
        } else {
            ControlMode::Idle
        }
    }

    fn sync_control_window(&mut self) -> Task<Message> {
        let Some(id) = self.control_id else {
            return Task::none();
        };
        let desired = self.desired_control_mode();
        let now = Instant::now();
        let mut task = Task::none();
        if desired != self.control_mode {
            self.control_mode = desired;
            self.control_placements_left = 8;
            self.control_place_next = now;
            self.control_raise_next = now + Duration::from_millis(700);
            task = window::resize(id, control_window_size(desired)).map(|_: ()| Message::Noop);
        }
        if self.control_placements_left > 0 && now >= self.control_place_next {
            self.control_placements_left -= 1;
            self.control_place_next = Instant::now() + Duration::from_millis(110);
            task = Task::batch([task, self.place_control(id)]);
        } else if now >= self.control_raise_next {
            self.control_raise_next = now + Duration::from_millis(700);
            task = Task::batch([task, self.place_control(id)]);
        }
        task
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
        if self.control_mode == ControlMode::Problem {
            let message = self
                .failure
                .as_deref()
                .map(|value| truncate(value, 46))
                .unwrap_or_else(|| "دیکته در دسترس نیست.".to_string());
            let pill = container(
                text(message)
                    .font(font_regular())
                    .size(13)
                    .color(SILVER)
                    .align_x(text::Alignment::Center)
                    .width(Fill),
            )
            .padding([8, 14])
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(floating_panel);
            return mouse_area(
                container(pill)
                    .padding(4)
                    .width(Fill)
                    .height(Fill)
                    .style(transparent_style),
            )
            .on_press(Message::ShowHistory)
            .into();
        }

        let canvas = Canvas::new(PillCanvas {
            mode: self.control_mode,
            level: self.level,
            pulse: self.pulse,
        })
        .width(Fill)
        .height(Fill);

        mouse_area(canvas)
            .on_enter(Message::ControlHover(true))
            .on_exit(Message::ControlHover(false))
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
// Floating pill canvas (macOS ListeningFeedback equivalent)
// ----------------------------------------------------------------------

const PILL_MARGIN: f32 = 4.0;

fn pill_geometry(size: Size) -> (f32, f32, f32, f32, f32) {
    let width = (size.width - PILL_MARGIN * 2.0).max(4.0);
    let height = (size.height - PILL_MARGIN * 2.0).max(4.0);
    (
        PILL_MARGIN,
        PILL_MARGIN,
        width,
        height,
        (height * 0.5).min(11.0),
    )
}

fn recording_action(size: Size, position: Point) -> Option<Message> {
    let (x, y, width, height, _) = pill_geometry(size);
    let center_y = y + height * 0.5;
    let cancel = Point::new(x + 22.0, center_y);
    let finish = Point::new(x + width - 22.0, center_y);
    let hit_radius = 17.0;
    if (position.x - cancel.x).hypot(position.y - cancel.y) <= hit_radius {
        Some(Message::ControlCancel)
    } else if (position.x - finish.x).hypot(position.y - finish.y) <= hit_radius {
        Some(Message::ControlFinish)
    } else {
        None
    }
}

struct PillCanvas {
    mode: ControlMode,
    level: f32,
    pulse: u64,
}

impl canvas::Program<Message> for PillCanvas {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let canvas::Event::Mouse(event) = event else {
            return None;
        };
        let position = cursor.position_in(bounds)?;
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => match self.mode {
                ControlMode::Idle | ControlMode::Hover => {
                    Some(canvas::Action::publish(Message::ControlStart).and_capture())
                }
                ControlMode::Recording => recording_action(bounds.size(), position)
                    .map(|message| canvas::Action::publish(message).and_capture()),
                ControlMode::Finishing | ControlMode::Problem => None,
            },
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                Some(canvas::Action::publish(Message::ShowHistory).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        draw_pill(&mut frame, self.mode, self.level, self.pulse, bounds.size());
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let Some(position) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        let clickable = match self.mode {
            ControlMode::Idle | ControlMode::Hover => true,
            ControlMode::Recording => recording_action(bounds.size(), position).is_some(),
            ControlMode::Finishing | ControlMode::Problem => false,
        };
        if clickable {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

fn draw_pill(frame: &mut Frame, mode: ControlMode, level: f32, pulse: u64, size: Size) {
    let (x, y, width, height, radius) = pill_geometry(size);
    let top_left = Point::new(x, y);
    let pill_size = Size::new(width, height);

    // Soft drop shadow and the raised -> background gradient of the macOS panel.
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(x - 1.5, y - 0.5),
            Size::new(width + 3.0, height + 3.0),
            (radius + 1.5).into(),
        ),
        Color::from_rgba(0.0, 0.0, 0.0, 0.26),
    );
    let gradient =
        canvas::gradient::Linear::new(Point::new(x, y), Point::new(x + width, y + height))
            .add_stop(0.0, mix(RAISED, SURFACE, 0.25))
            .add_stop(1.0, mix(BG, SURFACE, 0.45));
    frame.fill(
        &Path::rounded_rectangle(top_left, pill_size, radius.into()),
        canvas::Gradient::from(gradient),
    );
    frame.stroke(
        &Path::rounded_rectangle(top_left, pill_size, radius.into()),
        Stroke::default()
            .with_width(1.0)
            .with_color(Color { a: 0.9, ..BORDER }),
    );

    let center = Point::new(x + width * 0.5, y + height * 0.5);
    match mode {
        ControlMode::Idle => {
            let dash_width = 26.0;
            let dash_height = 4.0;
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(center.x - dash_width * 0.5, center.y - dash_height * 0.5),
                    Size::new(dash_width, dash_height),
                    2.0.into(),
                ),
                Color { a: 0.92, ..SILVER },
            );
        }
        ControlMode::Hover => draw_mic(frame, center),
        ControlMode::Recording => {
            let cancel = Point::new(x + 22.0, center.y);
            let finish = Point::new(x + width - 22.0, center.y);
            draw_circle_button(frame, cancel, false);
            draw_cancel_glyph(frame, cancel);
            draw_circle_button(frame, finish, true);
            draw_finish_glyph(frame, finish);
            draw_wave(frame, center, level, pulse);
        }
        ControlMode::Finishing => draw_spinner(frame, center, pulse),
        ControlMode::Problem => {}
    }
}

fn draw_circle_button(frame: &mut Frame, center: Point, primary: bool) {
    let radius = 14.0;
    let background = if primary { SILVER } else { RAISED };
    frame.fill(&Path::circle(center, radius), background);
    if !primary {
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_width(1.0)
                .with_color(Color { a: 0.85, ..BORDER }),
        );
    }
}

fn draw_cancel_glyph(frame: &mut Frame, center: Point) {
    let arm = 4.1;
    let stroke = Stroke::default().with_width(2.0).with_color(SILVER);
    frame.stroke(
        &Path::line(
            Point::new(center.x - arm, center.y - arm),
            Point::new(center.x + arm, center.y + arm),
        ),
        stroke,
    );
    frame.stroke(
        &Path::line(
            Point::new(center.x - arm, center.y + arm),
            Point::new(center.x + arm, center.y - arm),
        ),
        stroke,
    );
}

fn draw_finish_glyph(frame: &mut Frame, center: Point) {
    let path = Path::new(|builder| {
        builder.move_to(Point::new(center.x - 5.2, center.y + 0.2));
        builder.line_to(Point::new(center.x - 1.5, center.y + 4.0));
        builder.line_to(Point::new(center.x + 5.6, center.y - 4.2));
    });
    frame.stroke(&path, Stroke::default().with_width(2.2).with_color(BG));
}

fn draw_mic(frame: &mut Frame, center: Point) {
    let color = SILVER;
    // Capsule.
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(center.x - 4.5, center.y - 12.5),
            Size::new(9.0, 17.5),
            4.5.into(),
        ),
        color,
    );
    // Cradle around the capsule.
    let cradle = Path::new(|builder| {
        builder.move_to(Point::new(center.x - 8.5, center.y - 4.0));
        builder.quadratic_curve_to(
            Point::new(center.x - 8.5, center.y + 8.2),
            Point::new(center.x, center.y + 8.2),
        );
        builder.quadratic_curve_to(
            Point::new(center.x + 8.5, center.y + 8.2),
            Point::new(center.x + 8.5, center.y - 4.0),
        );
    });
    let stroke = Stroke::default().with_width(1.8).with_color(color);
    frame.stroke(&cradle, stroke);
    frame.stroke(
        &Path::line(
            Point::new(center.x, center.y + 8.2),
            Point::new(center.x, center.y + 12.0),
        ),
        stroke,
    );
    frame.stroke(
        &Path::line(
            Point::new(center.x - 4.6, center.y + 12.0),
            Point::new(center.x + 4.6, center.y + 12.0),
        ),
        stroke,
    );
}

fn draw_wave(frame: &mut Frame, center: Point, level: f32, pulse: u64) {
    let bars = 9;
    let spacing = 7.0;
    let bar_width = 2.5;
    let energy = (0.18 + level * 0.82).clamp(0.0, 1.0);
    let start = center.x - (bars as f32 - 1.0) * 0.5 * spacing - bar_width * 0.5;
    for index in 0..bars {
        let phase = pulse as f32 * 0.26 + index as f32 * 0.85;
        let idle = 0.24 + 0.13 * (phase * 0.55).sin();
        let ripple = 0.05 * (phase * 1.7).sin();
        let voice = energy * 0.55 * (phase * 0.9).sin().abs();
        let taper = ((index as f32 + 1.0) / (bars as f32 + 1.0) * std::f32::consts::PI).sin();
        let amount = ((idle + ripple + voice).max(0.12) * (0.45 + 0.55 * taper)).clamp(0.0, 1.0);
        let bar_height = 4.0 + 20.0 * amount;
        let alpha = (0.48 + 0.52 * amount).clamp(0.0, 1.0);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(start + index as f32 * spacing, center.y - bar_height * 0.5),
                Size::new(bar_width, bar_height),
                (bar_width * 0.5).into(),
            ),
            Color { a: alpha, ..SILVER },
        );
    }
}

fn draw_spinner(frame: &mut Frame, center: Point, pulse: u64) {
    let dots = 8;
    let orbit = 7.4;
    for index in 0..dots {
        let angle = index as f32 / dots as f32 * std::f32::consts::TAU + pulse as f32 * 0.24;
        let position = Point::new(
            center.x + angle.cos() * orbit,
            center.y + angle.sin() * orbit,
        );
        let distance = (index as f32 - pulse as f32 * 0.32).rem_euclid(dots as f32);
        let brightness = 1.0 - distance / dots as f32;
        let alpha = (0.18 + 0.82 * brightness).clamp(0.0, 1.0);
        frame.fill(&Path::circle(position, 1.7), Color { a: alpha, ..SILVER });
    }
}

fn transparent_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(CLEAR.into()),
        ..container::Style::default()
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
        size: control_window_size(ControlMode::Idle),
        position: window::Position::SpecificWith(|window_size, monitor_size| {
            let x = ((monitor_size.width - window_size.width) / 2.0).max(0.0);
            let y = (monitor_size.height - window_size.height - 8.0).max(0.0);
            Point::new(x, y)
        }),
        min_size: Some(Size::new(48.0, 16.0)),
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
        window::settings::PlatformSpecific {
            application_id: application_id.to_string(),
            // The floating control behaves like a non-activating panel: on
            // X11 an override-redirect window never takes keyboard focus from
            // the editor, so click dictation can paste straight into it.
            override_redirect: floating_control,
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
            radius: 19.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.38),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 7.0,
        },
        ..container::Style::default()
    }
}
