# Changelog

## 1.4.0 (desktop) — 2026-12-29

- Added native Linux and Windows versions in `desktop/`, a Rust/Iced app that reuses the
  vendored TinyASR/TinyLID engine and the same offline models as the macOS app. The macOS Swift
  app is unchanged.
- Hold **F8** to dictate (or choose Ctrl+Alt+Space, Ctrl+Shift+Space, Ctrl+Alt+D), or click the
  floating control to start/finish/cancel. A tray icon and a settings/history window provide
  language selection, live typing, clipboard restore, hotkey choice, clear history and quit.
- Automatic Persian/English detection with TinyLID, manual language modes, live transcript in
  history, and final-text insertion with Ctrl+V. Live typing types committed sentences while
  speaking with the unmodified F8 hold key.
- Linux/Windows focus handling: AVA remembers the editor window before the floating control is
  clicked and returns focus before inserting; under X11 it uses `_NET_ACTIVE_WINDOW`, under
  Windows it tracks the foreground window and restores it with `SetForegroundWindow`.
- Clipboard text is restored after a successful paste by default; if insertion fails, the
  transcript stays on the clipboard for a manual Ctrl+V. With clipboard restore disabled, the
  full transcript (not only the untyped suffix) is left on the clipboard.
- Wayland sessions are detected explicitly: AVA reports that global hold hotkeys are
  unavailable, click dictation keeps the transcript in history and on the clipboard for Ctrl+V,
  and tray-started dictation can still insert directly where the compositor supports a virtual
  keyboard. X11 and Windows keep full hotkey, focus-return and live-typing support.
- The floating control is placed inside the usable work area above the Windows taskbar or Linux
  panel. Bundled Vazirmatn font gives proper Persian shaping through cosmic-text.
- CPAL microphone capture with channel averaging and linear 16 kHz resampling; single-instance
  lock; `--self-test detect|fa|en|auto WAV` offline harness; unit tests for transcript,
  settings, prefix revision and audio helpers.
- Linux packaging (`scripts/build-linux.sh`, `install.sh`, `.desktop` entry, icon, README) and
  Windows packaging (`scripts/build-windows.ps1`), plus a GitHub Actions workflow that builds
  Linux x86_64/aarch64 and Windows x64 packages and attaches tagged releases.
- Documented Linux/X11 and Wayland differences, Windows usage, and build instructions in
  English and Persian.

## 1.4 — 2026-12-28 (macOS)

- Added automatic Persian/English spoken-language detection with TinyLID (from the TinyASR
  project). The first part of each utterance is buffered, cleaned by Silero VAD and scored
  between `fa` and `en`; recognition starts in the detected language and the buffered audio is
  fed to it. If Fn is released before a confident decision, AVA picks the most likely language
  from everything recorded.
- Added «تشخیص خودکار زبان» to the language menu and made it the default. Manual Persian and
  English modes are still available.
- The listening panel now shows «تشخیص زبان…» and then «زبان: فارسی» or «زبان: English» when
  the language is chosen.
- Runtime model resources now include `tinylid.bin`.
- Added a public source tree, reproducible model download/build/package scripts and bilingual
  documentation.

## Earlier versions

- 1.3 — renamed the app to AVA; animated waveform and start/stop sounds; stable local code
  signing so permissions survive rebuilds.
- 1.2 and earlier — local Persian/English dictation with TinyASR, Fn push-to-talk, live text
  insertion via Accessibility, and permission handling.
