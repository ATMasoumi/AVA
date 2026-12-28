//! Offline recognition and spoken-language detection.
//!
//! One worker thread owns every TinyASR/TinyLID model. The UI talks to it
//! through a command channel and receives plain text events back, so the audio
//! callback and the GUI thread never block on inference.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use tinyasr::lid::{Mode as LidMode, Model as LidModel};
use tinyasr::{Event, Models, Options, Session, Word};
use uuid::Uuid;

use crate::config::{LanguageMode, SpeechLanguage};

/// Sample rate expected by TinyASR and TinyLID (mono f32 in [-1, 1]).
pub const SAMPLE_RATE: u32 = 16_000;
const PUSH_SAMPLES: usize = 2_560; // 160 ms, the same chunk the macOS app uses
const DETECT_FIRST: usize = 8_000; // 0.5 s
const DETECT_STEP: usize = 4_000; // every 0.25 s
const LID_WINDOW: usize = 480_000; // tinylid only hears the first 30 s

/// Running transcript assembled from TinyASR session events.
#[derive(Debug, Default, Clone)]
pub struct Transcript {
    committed: Vec<Word>,
    partial: Vec<Word>,
    before_final: Option<String>,
}

impl Transcript {
    pub fn receive(&mut self, events: impl IntoIterator<Item = Event>) {
        for event in events {
            match event {
                Event::Commit(words) => {
                    self.committed.extend(words);
                    self.partial.clear();
                }
                Event::Replace(words) => {
                    self.before_final = Some(Self::render(&self.committed, &self.partial));
                    self.committed = words;
                    self.partial.clear();
                }
                Event::Partial { open, tail } => {
                    self.partial = open;
                    self.partial.extend(tail);
                }
                Event::Eou { .. } => {}
            }
        }
    }

    fn render(committed: &[Word], partial: &[Word]) -> String {
        let mut result = String::new();
        for word in committed.iter().chain(partial) {
            if word.text.is_empty() {
                continue;
            }
            let needs_space = !result.is_empty()
                && !result.ends_with(char::is_whitespace)
                && !word.text.starts_with(char::is_whitespace)
                && !word.join;
            if needs_space {
                result.push(' ');
            }
            result.push_str(&word.text);
        }
        result
    }

    pub fn live_text(&self) -> String {
        Self::render(&self.committed, &self.partial)
    }

    pub fn committed_text(&self) -> String {
        Self::render(&self.committed, &[])
    }

    #[allow(dead_code)]
    pub fn unformatted_final_text(&self) -> String {
        self.before_final
            .clone()
            .unwrap_or_else(|| self.live_text())
    }
}

struct ModelStore {
    resources: PathBuf,
    models: HashMap<SpeechLanguage, &'static Models>,
}

impl ModelStore {
    fn new(resources: PathBuf) -> Self {
        Self {
            resources,
            models: HashMap::new(),
        }
    }

    fn model(&mut self, language: SpeechLanguage) -> Result<&'static Models, String> {
        if let Some(model) = self.models.get(&language) {
            return Ok(*model);
        }
        let asr = self
            .resources
            .join(format!("{}.tzf", language.model_name()));
        let vad = self.resources.join("silero_vad.onnx");
        if !asr.is_file() {
            return Err(format!(
                "فایل مدل {} پیدا نشد. مدل‌ها را در پوشهٔ resources قرار دهید.",
                asr.display()
            ));
        }
        if !vad.is_file() {
            return Err(format!(
                "فایل silero_vad.onnx پیدا نشد ({}).",
                vad.display()
            ));
        }
        let mut model = Models::load_file(&asr, &vad)
            .map_err(|error| format!("بارگیری مدل {} ناموفق بود: {error}", language.title()))?;
        model.set_threads(worker_threads());
        // Models deliberately live for the whole process: sessions borrow them
        // and keeping one copy avoids reloading 30+ MB from disk for each take.
        let model: &'static Models = Box::leak(Box::new(model));
        self.models.insert(language, model);
        Ok(model)
    }
}

fn worker_threads() -> usize {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2)
        .clamp(1, 4)
}

struct Detector {
    model: LidModel,
    persian: usize,
    english: usize,
    language_count: usize,
}

#[derive(Debug, Clone, Copy)]
struct Detection {
    language: SpeechLanguage,
    winner: f32,
    ratio: f32,
}

impl Detector {
    fn load(resources: &Path) -> Option<Self> {
        let lid = std::fs::read(resources.join("tinylid.bin")).ok()?;
        let vad = std::fs::read(resources.join("silero_vad.onnx")).ok()?;
        let mut model = LidModel::from_bytes(&lid).ok()?;
        if model.set_vad(&vad).is_err() {
            return None;
        }
        model.set_threads(worker_threads());
        let languages = model.languages().to_vec();
        let persian = languages.iter().position(|code| code == "fa")?;
        let english = languages.iter().position(|code| code == "en")?;
        let language_count = languages.len();
        Some(Self {
            model,
            persian,
            english,
            language_count,
        })
    }

    /// Mirrors the macOS LanguageDetector: keep only speech (Silero VAD), then
    /// score it with TinyLID and compare the Persian and English probabilities.
    fn detect(&self, samples: &[f32]) -> Option<Detection> {
        if samples.is_empty() {
            return None;
        }
        let input = &samples[..samples.len().min(LID_WINDOW)];
        // Keep only speech as Silero VAD hears it (music, noise and silence
        // are dropped), then score that with TinyLID. This mirrors the macOS
        // LanguageDetector; with no speech yet, stay undecided.
        let speech = self.model.speech(input)?;
        if speech.is_empty() {
            return None;
        }
        let probabilities = self.model.predict(&speech, LidMode::Fast);
        if probabilities.len() < self.language_count {
            return None;
        }
        let persian = probabilities[self.persian].max(0.0);
        let english = probabilities[self.english].max(0.0);
        let winner = persian.max(english);
        if winner <= 0.0 {
            return None;
        }
        let loser = persian.min(english);
        Some(Detection {
            language: if persian >= english {
                SpeechLanguage::Persian
            } else {
                SpeechLanguage::English
            },
            winner,
            ratio: winner / loser.max(0.000_001),
        })
    }
}

#[derive(Debug)]
pub enum RecognitionCommand {
    /// Load the models needed for this mode and report [`RecognitionEvent::Ready`].
    Prewarm(LanguageMode),
    Begin {
        id: Uuid,
        mode: LanguageMode,
    },
    Push {
        id: Uuid,
        samples: Vec<f32>,
    },
    End {
        id: Uuid,
        discard: bool,
    },
}

#[derive(Debug)]
pub enum RecognitionEvent {
    Ready,
    Language {
        id: Uuid,
        language: SpeechLanguage,
    },
    Transcript {
        id: Uuid,
        text: String,
        committed: String,
    },
    Finished {
        id: Uuid,
        text: Option<String>,
        language: Option<SpeechLanguage>,
    },
    Error {
        id: Option<Uuid>,
        message: String,
    },
}

pub struct RecognitionHandle {
    pub commands: Sender<RecognitionCommand>,
    pub events: Receiver<RecognitionEvent>,
}

pub fn spawn(resources: PathBuf) -> RecognitionHandle {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("ava-recognition".into())
        .spawn(move || {
            let mut worker = RecognitionWorker::new(resources, event_tx);
            worker.run(command_rx);
        });
    RecognitionHandle {
        commands: command_tx,
        events: event_rx,
    }
}

struct RecognitionWorker {
    models: ModelStore,
    resources: PathBuf,
    events: Sender<RecognitionEvent>,
    detector: Option<Detector>,
    detector_checked: bool,
    session: Option<Session<'static>>,
    transcript: Transcript,
    current_id: Option<Uuid>,
    pending: Vec<f32>,
    buffered: Vec<f32>,
    mode: LanguageMode,
    next_detection: usize,
    active_language: Option<SpeechLanguage>,
}

impl RecognitionWorker {
    fn new(resources: PathBuf, events: Sender<RecognitionEvent>) -> Self {
        Self {
            models: ModelStore::new(resources.clone()),
            resources,
            events,
            detector: None,
            detector_checked: false,
            session: None,
            transcript: Transcript::default(),
            current_id: None,
            pending: Vec::new(),
            buffered: Vec::new(),
            mode: LanguageMode::Auto,
            next_detection: 0,
            active_language: None,
        }
    }

    fn run(&mut self, commands: Receiver<RecognitionCommand>) {
        while let Ok(command) = commands.recv() {
            match command {
                RecognitionCommand::Prewarm(mode) => self.prewarm(mode),
                RecognitionCommand::Begin { id, mode } => self.begin(id, mode),
                RecognitionCommand::Push { id, samples } => self.push(id, samples),
                RecognitionCommand::End { id, discard } => self.end(id, discard),
            }
        }
    }

    fn emit(&self, event: RecognitionEvent) {
        let _ = self.events.send(event);
    }

    fn ensure_detector(&mut self) {
        if !self.detector_checked {
            self.detector_checked = true;
            self.detector = Detector::load(&self.resources);
        }
    }

    fn prewarm(&mut self, mode: LanguageMode) {
        let result = (|| -> Result<(), String> {
            match mode {
                LanguageMode::Auto => {
                    self.models.model(SpeechLanguage::Persian)?;
                    self.models.model(SpeechLanguage::English)?;
                    self.ensure_detector();
                }
                LanguageMode::Persian => {
                    self.models.model(SpeechLanguage::Persian)?;
                }
                LanguageMode::English => {
                    self.models.model(SpeechLanguage::English)?;
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.emit(RecognitionEvent::Ready),
            Err(message) => self.emit(RecognitionEvent::Error { id: None, message }),
        }
    }

    fn begin(&mut self, id: Uuid, mode: LanguageMode) {
        self.pending.clear();
        self.buffered.clear();
        self.session = None;
        self.transcript = Transcript::default();
        self.current_id = Some(id);
        self.mode = mode;
        self.next_detection = 0;
        self.active_language = mode.language();
        if let Some(language) = mode.language() {
            if let Err(message) = self.open_session(language) {
                self.emit(RecognitionEvent::Error {
                    id: Some(id),
                    message,
                });
            }
        }
    }

    fn open_session(&mut self, language: SpeechLanguage) -> Result<(), String> {
        let model = self.models.model(language)?;
        let start = Instant::now();
        let options = Options {
            clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
            ..Options::default()
        };
        let session = Session::new(model, language.code(), options)?;
        self.session = Some(session);
        self.transcript = Transcript::default();
        self.active_language = Some(language);
        Ok(())
    }

    fn push(&mut self, id: Uuid, samples: Vec<f32>) {
        if self.current_id != Some(id) || samples.is_empty() {
            return;
        }
        if self.session.is_some() {
            self.pending.extend_from_slice(&samples);
            if self.pending.len() >= PUSH_SAMPLES {
                if self.emit_partial() {
                    self.pending.clear();
                }
            }
        } else if self.mode == LanguageMode::Auto {
            self.buffered.extend_from_slice(&samples);
            self.try_detect_language(id);
        }
    }

    /// Run inference on buffered samples, emit a transcript update, and clear
    /// the pending buffer. Returns false if inference failed.
    fn emit_partial(&mut self) -> bool {
        let id = match self.current_id {
            Some(id) => id,
            None => return false,
        };
        let result = match self.session.as_mut() {
            Some(session) => {
                let events = session.push(&self.pending);
                self.transcript.receive(events);
                Ok(self.emit_transcript(id))
            }
            None => Err("نشست تشخیص آماده نیست.".to_string()),
        };
        match result {
            Ok(()) => true,
            Err(message) => {
                self.pending.clear();
                self.emit(RecognitionEvent::Error {
                    id: Some(id),
                    message,
                });
                false
            }
        }
    }

    fn emit_transcript(&self, id: Uuid) {
        self.emit(RecognitionEvent::Transcript {
            id,
            text: self.transcript.live_text(),
            committed: self.transcript.committed_text(),
        });
    }

    fn try_detect_language(&mut self, id: Uuid) {
        if self.buffered.len() < DETECT_FIRST || self.buffered.len() < self.next_detection {
            return;
        }
        self.next_detection = self.buffered.len() + DETECT_STEP;
        self.ensure_detector();
        let detection = self
            .detector
            .as_ref()
            .and_then(|d| d.detect(&self.buffered));
        let Some(detection) = detection else {
            // No detector at all: fall back to Persian, as macOS does. If the
            // detector exists but has not heard clear speech yet, keep waiting.
            if self.detector.is_none() {
                self.adopt(SpeechLanguage::Persian, Some(id));
            }
            return;
        };
        // Wait for a clear winner so a first ambiguous word does not lock the
        // whole sentence to the wrong language.
        if detection.winner >= 0.06 && detection.ratio >= 2.5 {
            self.adopt(detection.language, Some(id));
        }
    }

    fn adopt(&mut self, language: SpeechLanguage, id: Option<Uuid>) {
        if let Err(message) = self.open_session(language) {
            self.buffered.clear();
            self.emit(RecognitionEvent::Error { id, message });
            return;
        }
        if let Some(id) = id {
            self.emit(RecognitionEvent::Language { id, language });
        }
        let audio = std::mem::take(&mut self.buffered);
        if !audio.is_empty() {
            self.pending = audio;
            if self.emit_partial() {
                self.pending.clear();
            }
        }
    }

    fn end(&mut self, id: Uuid, discard: bool) {
        if self.current_id != Some(id) {
            self.emit(RecognitionEvent::Finished {
                id,
                text: None,
                language: None,
            });
            return;
        }
        if !discard && self.session.is_none() && self.mode == LanguageMode::Auto {
            // Time is up: pick the most likely language even with little evidence.
            self.ensure_detector();
            let detected = self
                .detector
                .as_ref()
                .and_then(|detector| detector.detect(&self.buffered))
                .map(|result| result.language)
                .unwrap_or(SpeechLanguage::Persian);
            self.adopt(detected, Some(id));
        }
        let mut text = None;
        if !discard {
            if let Some(session) = self.session.as_mut() {
                if !self.pending.is_empty() {
                    let events = session.push(&self.pending);
                    self.transcript.receive(events);
                }
                let events = session.finish();
                self.transcript.receive(events);
                text = Some(self.transcript.live_text());
            }
        }
        let language = self.active_language;
        self.session = None;
        self.current_id = None;
        self.pending.clear();
        self.buffered.clear();
        self.emit(RecognitionEvent::Finished { id, text, language });
    }
}

/// Synchronously transcribe 16 kHz mono samples. Used by `--self-test` and tests.
pub fn transcribe_samples(
    resources: &Path,
    language: SpeechLanguage,
    samples: &[f32],
) -> Result<(String, bool), String> {
    let mut store = ModelStore::new(resources.to_path_buf());
    let model = store.model(language)?;
    let start = Instant::now();
    let options = Options {
        clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
        ..Options::default()
    };
    let mut session = Session::new(model, language.code(), options)?;
    let mut transcript = Transcript::default();
    let mut saw_live = false;
    for chunk in samples.chunks(PUSH_SAMPLES) {
        transcript.receive(session.push(chunk));
        saw_live |= !transcript.live_text().is_empty();
    }
    transcript.receive(session.finish());
    Ok((transcript.live_text(), saw_live))
}

/// Detect the spoken language of 16 kHz mono samples. Used by `--self-test language`.
pub fn detect_samples(resources: &Path, samples: &[f32]) -> Option<SpeechLanguage> {
    let detector = Detector::load(resources)?;
    detector.detect(samples).map(|result| result.language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.to_string(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn transcript_renders_spaces_and_join_flags() {
        let mut transcript = Transcript::default();
        transcript.receive([
            Event::Commit(vec![word("سلام", false), word("دنیا", false)]),
            Event::Partial {
                open: vec![word("!", false)],
                tail: vec![],
            },
        ]);
        assert_eq!(transcript.live_text(), "سلام دنیا !");
        assert_eq!(transcript.committed_text(), "سلام دنیا");

        let mut transcript = Transcript::default();
        transcript.receive([Event::Commit(vec![
            word("سلام", false),
            word("،", true),
            word("دنیا", false),
        ])]);
        assert_eq!(transcript.live_text(), "سلام، دنیا");
    }

    #[test]
    fn replace_keeps_unformatted_final_text() {
        let mut transcript = Transcript::default();
        transcript.receive([
            Event::Commit(vec![word("hello", false), word("world", false)]),
            Event::Replace(vec![word("Hello,", false), word("world.", false)]),
        ]);
        assert_eq!(transcript.live_text(), "Hello, world.");
        assert_eq!(transcript.unformatted_final_text(), "hello world");
    }

    #[test]
    fn partial_is_replaced_not_appended() {
        let mut transcript = Transcript::default();
        transcript.receive([Event::Partial {
            open: vec![word("یک", false)],
            tail: vec![],
        }]);
        transcript.receive([Event::Partial {
            open: vec![word("یک", false), word("دو", false)],
            tail: vec![],
        }]);
        assert_eq!(transcript.live_text(), "یک دو");
    }
}
