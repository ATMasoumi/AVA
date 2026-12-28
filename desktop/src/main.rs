//! AVA desktop — offline Persian & English dictation for Linux and Windows.
//!
//! The macOS app lives in `../app-source` and is unchanged; this binary shares
//! the vendored TinyASR/TinyLID library in `../upstream` and the same models.

// Release builds are GUI applications: do not open a console window on Windows
// when AVA.exe is double-clicked. `--version` and `--self-test` still work with
// redirected/piped standard output.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod app;
mod audio;
mod config;
mod icon;
mod input;
mod platform;
mod recognition;
mod single_instance;
mod tray;

use std::io::Write;

use config::SpeechLanguage;

fn main() -> iced::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let arguments: Vec<String> = std::env::args().collect();

    if arguments.len() == 2 && matches!(arguments[1].as_str(), "--version" | "-V") {
        println!(
            "AVA {} (offline Persian & English dictation, Linux/Windows)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if arguments.len() == 2 && matches!(arguments[1].as_str(), "--help" | "-h") {
        print_help();
        return Ok(());
    }
    if arguments.len() >= 2 && arguments[1] == "--self-test" {
        if let Err(error) = self_test(&arguments) {
            eprintln!("AVA self-test failed: {error}");
            std::process::exit(1);
        }
        return Ok(());
    }

    // Hold the single-instance lock for the lifetime of the GUI process.
    let _instance = single_instance::acquire();
    if _instance.is_none() {
        eprintln!("AVA is already running.");
        return Ok(());
    }

    app::run()
}

fn print_help() {
    println!(
        "AVA {} — offline Persian & English dictation\n\n\
         Usage:\n  \
           ava                         start AVA (tray icon, floating control, history window)\n  \
           ava --version               print version\n  \
           ava --self-test detect WAV  print spoken language (fa/en) of a 16 kHz PCM/float WAV\n  \
           ava --self-test fa WAV      transcribe a Persian WAV through TinyASR\n  \
           ava --self-test en WAV      transcribe an English WAV through TinyASR\n  \
           ava --self-test auto WAV    detect + transcribe, printing \"<lang>\\t<text>\"\n\n\
         Environment:\n  \
           AVA_RESOURCES               directory containing fa.tzf, en-ru-uk.tzf, silero_vad.onnx and tinylid.bin\n\n\
         Hold F8 to dictate, click the floating control at the bottom of the screen, or use the tray menu.",
        env!("CARGO_PKG_VERSION")
    );
}

fn self_test(arguments: &[String]) -> Result<(), String> {
    let Some(mode) = arguments.get(2) else {
        return Err("missing self-test mode (detect, fa, en or auto)".into());
    };
    let Some(path) = arguments.get(3) else {
        return Err("missing WAV path".into());
    };
    let resources = config::resources_dir().ok_or_else(|| {
        "model files not found; run scripts/download-models.sh or set AVA_RESOURCES".to_string()
    })?;
    let samples = audio::read_wav_16k(std::path::Path::new(path))?;
    if samples.is_empty() {
        return Err("WAV file contains no audio".into());
    }
    match mode.as_str() {
        "detect" => {
            let language = recognition::detect_samples(&resources, &samples)
                .ok_or_else(|| "no speech or detector unavailable".to_string())?;
            println!("{}", language.code());
        }
        "fa" | "en" => {
            let language = if mode == "fa" {
                SpeechLanguage::Persian
            } else {
                SpeechLanguage::English
            };
            let (text, saw_live) = recognition::transcribe_samples(&resources, language, &samples)?;
            if !saw_live || text.trim().is_empty() {
                return Err("No streaming speech was recognized.".into());
            }
            println!("{text}");
        }
        "auto" => {
            let detected = recognition::detect_samples(&resources, &samples);
            let language = detected.unwrap_or(SpeechLanguage::Persian);
            let (text, _) = recognition::transcribe_samples(&resources, language, &samples)?;
            println!("{}\t{}", language.code(), text);
        }
        other => return Err(format!("unknown self-test mode: {other}")),
    }
    let _ = std::io::stdout().flush();
    Ok(())
}
