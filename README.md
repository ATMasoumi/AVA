# AVA — Offline Persian & English Dictation for macOS, Linux & Windows

[![Latest release](https://img.shields.io/github/v/release/ATMasoumi/AVA?style=flat-square)](https://github.com/ATMasoumi/AVA/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)
![Platforms: macOS 14+ · Linux · Windows 10/11](https://img.shields.io/badge/platform-macOS%2014%2B%20%7C%20Linux%20%7C%20Windows%2010%2F11-black?style=flat-square)
![Architectures: arm64 | x86_64](https://img.shields.io/badge/architectures-arm64%20%7C%20x86__64-lightgrey?style=flat-square)

<img src="Resources/AVA-Icon.png" width="120" alt="AVA app icon">

**AVA** is a small dictation app for macOS, Linux and Windows. Focus any text field,
**hold the dictation key** (Fn on macOS, F8 on Linux and Windows), speak in Persian or
English, and release. AVA detects the spoken language automatically, transcribes your speech
with TinyASR, and types the text where your cursor is.

Everything runs **on-device and offline**: the models are bundled with the app, audio never
leaves your computer, and AVA makes no network requests.

[فارسی](#فارسی) · [Download](https://github.com/ATMasoumi/AVA/releases/latest) · [Build from source](#build-from-source)

---

## Features

- **Automatic Persian/English detection** using TinyLID. Manual `فارسی` / `English` override is
  available from the tray/menu bar and the settings panel.
- **Hold to dictate** in almost any app with a focused text field: **Fn** on macOS,
  **F8** on Linux and Windows (or choose Ctrl+Alt+Space, Ctrl+Shift+Space or Ctrl+Alt+D as a
  hold chord).
- **Click to dictate** from the same compact floating pill as macOS, pinned to the bottom
  centre of the screen: a small dash that expands into a microphone button on hover, then
  shows cancel, a live waveform and finish while recording. Right-click the pill for history.
- **Dictation history** stored locally, with one-click copy, language badges and transcript
  previews.
- **Live typing** (default on Linux/Windows with F8): committed sentences are typed into the
  focused editor while you speak; the final pass still pastes/replaces any revised ending.
- **Fully offline and private**: speech recognition, language detection and text insertion all
  happen locally. No telemetry, no accounts, no network.
- **Native apps on every desktop**:
  - macOS 14+ (Sonoma or later), universal `arm64` + `x86_64` — Swift/AppKit app in
    [`app-source/`](app-source).
  - Linux `x86_64` and `aarch64` — Rust/Iced app in [`desktop/`](desktop), X11 and Wayland.
  - Windows 10/11 `x64` — the same Rust/Iced app, native install-free `.exe`.
- **Open source**: GPL-3.0-or-later, built on [TinyASR](https://github.com/dkaraush/tinyasr).
  The macOS Swift app and the Linux/Windows Rust app share the vendored recognizer in
  [`upstream/`](upstream) and the same model files.

## Install

### macOS

1. Download the latest **`AVA-<version>.dmg`** from
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest).
2. Open the DMG, drag **AVA** to **Applications**, and launch it from there.
3. On first launch, grant the three permissions AVA asks for:
   - **Microphone** — to record your dictation.
   - **Accessibility** — to type the transcript into the focused text field.
   - **Input Monitoring** — to receive the Fn key.
4. Click the AVA mic icon in the menu bar. Any permission that is still missing appears there
   with a shortcut to the matching System Settings page.

> **Gatekeeper note:** releases are signed with a local certificate, not notarized by Apple. On
> another Mac, macOS may refuse the first launch. Right-click (Control-click) AVA in Applications
> and choose **Open**; if macOS still blocks it, run:
>
> ```bash
> xattr -dr com.apple.quarantine /Applications/AVA.app
> ```
>
> See [Apple's guidance](https://support.apple.com/en-us/102445) for apps distributed outside
> the App Store.

### Linux

1. Download **`AVA-1.4.2-linux-x86_64.tar.gz`** (or `aarch64`) from
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) or the artifacts of the latest
   **Desktop (Linux & Windows)** workflow run.
2. Extract and run the installer:

   ```bash
   tar -xzf AVA-1.4.2-linux-x86_64.tar.gz
   cd AVA-1.4.2-linux-x86_64
   ./install.sh
   ```

   This installs the program to `~/.local/lib/ava`, the four model files to
   `~/.local/lib/ava/resources`, a launcher to your applications menu and an `ava` command in
   `~/.local/bin`. Set `PREFIX=/some/prefix` to install elsewhere. Remove it later with
   `~/.local/lib/ava/install.sh --uninstall`.
3. Start **AVA** from your applications menu or run `ava`.
4. Keep the `resources/` folder next to the `AVA` binary if you move it manually.

Requirements: x86_64 Linux with glibc 2.35+ (Ubuntu 22.04+, Debian 12+, Fedora 36+) or aarch64
Linux with glibc 2.39+ (Ubuntu 24.04+); the runtime libraries `libasound2` and `libxkbcommon`
(installed by default on desktop systems); a running X11 or Wayland desktop; and a default
PipeWire, PulseAudio or ALSA input device. No GTK, AppIndicator or Python runtime is required.

### Windows

1. Download **`AVA-1.4.2-windows-x64.zip`** from
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) or the latest
   **Desktop (Linux & Windows)** workflow artifacts.
2. Extract the **whole** zip to a folder, for example `C:\Tools\AVA`.
3. Run **`AVA.exe`**. Keep the `resources\` folder next to it. The executable is self-contained
   and does not need a Python runtime or the Visual C++ Redistributable.
4. AVA starts in the notification area (system tray) and shows its history window and the
   floating control at the bottom of the screen. Right-click the tray icon for history,
   start/stop, language, live typing and quit; left-click it to open history.

> **SmartScreen note:** community builds are not signed with a commercial Authenticode
> certificate. If Windows shows «Windows protected your PC», choose **More info → Run anyway**.

## Usage

1. Click into any editable text field in any app.
2. **Hold F8** (Linux/Windows) or **Fn** (macOS) and start speaking. The waveform reacts to your
   voice as AVA detects the language.
3. Release the key. AVA finishes the transcript and inserts the final text at the cursor.

To dictate with a click, hover the small floating dash at the bottom centre of the screen; it
expands into a microphone button just like the macOS control. Click it to start, click **×** to
discard or **✓** to finish and insert. A finished transcript appears in **Dictation History** and
is inserted into the original text field if it is still focused. With either control you can
dictate without a text field and read the live transcript in the history window. Right-click the
floating pill to open **Dictation History**.

Details:

- **Automatic detection** is the default. To force a language, choose «فارسی» or «English» from
  the tray/menu-bar menu, or open **تنظیمات** in the history window. «تشخیص خودکار زبان» switches
  back to automatic.
- If you release the key before a confident decision, AVA chooses the most likely language from
  the whole recording and transcribes it.
- **Focus while dictating:** on X11 the floating pill is a non-activating override-redirect
  window, so clicking it does not take keyboard focus from your editor; the pill stays above the
  panel at the bottom of the usable work area. On Windows the pill temporarily takes focus; AVA
  remembers the editor window and returns focus before pasting. Under Wayland see
  [Linux session notes](#linux-and-wayland-notes).
- **Microphone check:** if no audio arrives within 3 seconds, AVA stops and tells you that no
  microphone audio was received instead of hanging in a listening state.
- **Clipboard:** final text is inserted with Ctrl+V. By default AVA restores the previous plain
  text clipboard after a successful paste; turn this off in settings if you prefer to keep the
  transcript on the clipboard. If insertion is not possible, the transcript stays in history and
  on the clipboard for a manual Ctrl+V.
- **Live typing** is on by default with the F8 hold key: when a sentence/turn is committed,
  AVA types it into the focused editor immediately, then pastes the remaining and revised text
  when you release F8. With Ctrl/Alt hotkey chords the modifiers are still held while you speak,
  so live typing is disabled and the final text is pasted on release. Live typing also pauses
  automatically for click-control dictation; the text is inserted when you click «پایان».

### Linux and Wayland notes

- **X11:** everything works, including global hold hotkeys, the compact pill pinned above the
  panel, click dictation that keeps focus in the editor, live typing and clipboard paste.
- **Wayland:** compositors do not allow ordinary applications to grab global hotkeys or to
  read/restore the active window. AVA detects a Wayland session and shows a notice in place of
  pretending F8 is active; the floating control and history window still work. For click
  dictation, the finished transcript is saved in history and placed on the clipboard: click
  «شروع دیکته», speak, click «پایان», then paste with Ctrl+V in your editor. To have AVA insert
  text directly, start and stop dictation from the tray menu while your editor keeps focus.
  Where the compositor supports the virtual-keyboard protocol (for example wlroots/KDE), AVA
  types and pastes through it; otherwise the transcript stays on the clipboard for a manual
  Ctrl+V. Logging into the X11/Xorg session (if offered) enables every feature, including
  global hold hotkeys and automatic focus return from the floating control.
- Audio uses your default PipeWire/PulseAudio/ALSA device through CPAL. Nothing is recorded to
  disk.
- Settings and history live in `~/.local/share/ava/` (`config.json` and `history.json`).

### Windows notes

- Settings and history live in `%APPDATA%\AVA\`.
- Global hotkeys use `RegisterHotKey`; if another app already owns the chosen key, AVA reports
  it in the status bar and keeps working with the floating control and tray menu.
- If you use a keyboard layout where F8 is needed by another app, choose a hold chord in
  settings. Live typing is tied to F8; chords paste the final transcript on release.

### How automatic language detection works

While the language is undecided, AVA buffers the microphone audio. Starting at 0.5 s and every
0.25 s after that, it runs TinyLID on the buffered speech:

1. `tinylid_speech` uses Silero VAD to keep only actual speech (music, noise and silence are
   dropped).
2. `tinylid_predict` scores the speech across TinyLID's languages; AVA compares the
   probabilities for Persian (`fa`) and English (`en`).
3. Once the winner has probability ≥ 0.06 and is at least 2.5× the other language, AVA opens the
   TinyASR session for that language and feeds it the buffered audio. Detection takes only a few
   milliseconds, so the delay is dominated by waiting for enough speech.
4. If the key is released before that, AVA picks the higher-scoring language at release. If the
   detector cannot be loaded, it falls back to Persian; manual mode always bypasses detection.

## Build from source

The repository contains two independent front ends over one vendored engine:

| Platform | Front end | Location |
| --- | --- | --- |
| macOS 14+ | Swift / AppKit / SwiftUI | `app-source/` |
| Linux, Windows | Rust / Iced (tiny-skia + cosmic-text) | `desktop/` |
| All | TinyASR + TinyLID (no external crates) | `upstream/` |

### macOS

Requirements: macOS 14 or later with Xcode Command Line Tools (`xcode-select --install`), and a
Rust toolchain (edition 2024; tested with Cargo 1.101) with both Apple targets:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin

git clone https://github.com/ATMasoumi/AVA.git
cd AVA
./scripts/download-models.sh                 # fetch + verify models (~75 MB archive download)
ARCHS=arm64 ./scripts/build.sh               # faster: build only this Mac's architecture
./scripts/build.sh                           # output: build/AVA.app (universal)
open build/AVA.app
./scripts/package-dmg.sh                     # output: dist/AVA-1.4.2.dmg
```

macOS ties Accessibility, Input Monitoring and Microphone grants to the app's code signature.
`scripts/build.sh` uses the keychain identity **`TinyASR Local Signing`** if it exists; override
it with `CODESIGN_IDENTITY="Developer ID Application: ..."` or `CODESIGN_IDENTITY=-` for
ad-hoc signing. The published DMG is not notarized; for wider distribution sign with a Developer
ID and notarize with `notarytool`. The built app embeds the GPL corresponding source at
`Contents/Resources/Source.tar.gz`.

### Linux

Requirements: Rust (edition 2024, tested with 1.101), a C compiler, `pkg-config`, ALSA headers
(`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora) and XKB headers
(`libxkbcommon-dev` on Debian/Ubuntu, `libxkbcommon-devel` on Fedora):

```bash
sudo apt-get install -y build-essential pkg-config libasound2-dev libxkbcommon-dev
rustup toolchain install 1.101.0 --profile minimal
./scripts/download-models.sh
./scripts/build-linux.sh                     # output: dist/AVA-1.4.2-linux-<arch>.tar.gz

# Optional cross/native target selection:
TARGET=aarch64-unknown-linux-gnu ARCH_LABEL=aarch64 ./scripts/build-linux.sh
```

`scripts/build-linux.sh` runs `cargo build --release --locked` for `desktop/`, copies the binary,
the four model files, the installer, `.desktop` entry and icon into a staging folder, and writes
a tar.gz into `dist/`. The binary's model resolver looks for `AVA_RESOURCES`, then
`<exe dir>/resources`, then `<exe dir>/../share/ava`, then `desktop/../Resources` for development
builds.

### Windows

Requirements: Rust (edition 2024) with the MSVC build tools (`rustup` default host toolchain on
Windows) and PowerShell. Git Bash is only needed for `download-models.sh` if the models are not
already in `Resources\`.

```powershell
.\scripts\download-models.sh              # from Git Bash, or copy the four files into Resources\
.\scripts\build-windows.ps1               # output: dist\AVA-1.4.2-windows-x64.zip
.\scripts\build-windows.ps1 -Target x86_64-pc-windows-gnu -Arch x64   # cross with MinGW-w64
```

`scripts/build-windows.ps1` runs `cargo build --release --locked` and stages `AVA.exe`,
`resources\` and `README.txt` into a zip. Native MSVC builds link the C runtime statically
(`-C target-feature=+crt-static`), so the packaged executable runs on a stock Windows 10/11
installation. From macOS/Linux the same binary can be cross-compiled with `mingw-w64` by
setting `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc`,
`CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc` and building with
`-Target x86_64-pc-windows-gnu`.

### Self-test and tests

The desktop binary includes an offline self-test that exercises the exact model + session code
used by the GUI:

```bash
# Inside desktop/ (or use the packaged binary with AVA_RESOURCES pointing at resources/)
cargo test --manifest-path desktop/Cargo.toml
cargo run --manifest-path desktop/Cargo.toml -- --self-test detect path/to/16k.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test fa path/to/fa.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test en path/to/en.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test auto path/to/any.wav   # prints: fa<TAB>text
```

### Continuous integration

[`.github/workflows/desktop.yml`](.github/workflows/desktop.yml) builds Linux `x86_64`,
Linux `aarch64` and Windows `x64` packages on every relevant push and pull request, runs the
desktop tests and a binary smoke test, and uploads them as workflow artifacts. Pushing a `v*`
tag attaches the packages and `SHA256SUMS.txt` to a GitHub Release.

### Models

Model weights are not committed to Git; they are fetched from the
[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models)
model repository by `scripts/download-models.sh`:

| Archive | Unpacked file | Purpose |
| --- | --- | --- |
| `fa.tzf.gz` | `fa.tzf` | Persian speech recognition |
| `en-ru-uk.tzf.gz` | `en-ru-uk.tzf` | English speech recognition |
| `silero_vad.onnx.gz` | `silero_vad.onnx` | Voice activity detection |
| `tinylid.bin.gz` | `tinylid.bin` | Spoken language identification |

The script verifies the SHA-256 of every archive before unpacking it into `Resources/`. Desktop
release packages bundle these files so end users do not need to download models separately.

## Project structure

```text
.
├── app-source/                  Swift sources for the macOS app
│   ├── main.swift               App lifecycle, menus, Fn handling, dictation flow
│   ├── Recognition.swift        TinyASR + TinyLID wrappers, microphone, PCM conversion
│   ├── TextTarget.swift         Accessibility-based insertion into the focused field
│   ├── FnHID.swift              HID fallback for Fn events
│   ├── ListeningFeedback.swift  Floating dictation control, waveform and sounds
│   ├── DictationHistory.swift   Local transcript history and window
│   ├── Bridge.h                 Bridging header for tinyasr.h / tinylid.h / AVFoundation
│   └── Bridge.m                 ObjC helpers that turn AVAudioEngine tap exceptions into errors
├── desktop/                     Rust/Iced app for Linux and Windows
│   ├── src/
│   │   ├── main.rs              CLI entry point, --self-test, single-instance lock
│   │   ├── app.rs               Iced daemon, history/settings/control UI, dictation flow
│   │   ├── recognition.rs       Worker thread, TinyASR sessions, TinyLID detector, Transcript
│   │   ├── audio.rs             CPAL microphone capture, channel averaging, 16 kHz resampler
│   │   ├── input.rs             Clipboard + synthetic keyboard insertion worker
│   │   ├── platform/            Focus tracking/focus return (Windows, X11), work-area placement
│   │   ├── tray.rs              System tray (KSNI on Linux, Win32 on Windows)
│   │   ├── config.rs            Settings and history persistence
│   │   ├── icon.rs              Shared PNG icon decoding for window/tray/UI
│   │   └── single_instance.rs   Per-user single-instance lock
│   ├── assets/fonts/            Bundled Vazirmatn (OFL) for Persian shaping
│   ├── packaging/               Linux installer + .desktop/icon, Windows README
│   └── Cargo.toml / Cargo.lock
├── upstream/                    Vendored TinyASR + TinyLID Rust/C library (see upstream/UPSTREAM.md)
├── scripts/
│   ├── download-models.sh       Fetch + verify model files
│   ├── build.sh                 Build the macOS AVA.app and embed Source.tar.gz
│   ├── package-dmg.sh           Build AVA.app and create a DMG
│   ├── build-linux.sh           Build + package the Linux tar.gz
│   ├── build-windows.ps1        Build + package the Windows zip
│   └── draw-icon.swift          Renders the original microphone icon
├── Resources/                   AppIcon.icns, AVA-Icon.png; downloaded models land here
├── docs/                        Bilingual DMG guide
├── .github/workflows/desktop.yml  CI for Linux/Windows packages and tagged releases
├── Info.plist                   macOS bundle metadata
├── CHANGELOG.md
└── LICENSE                      GPL-3.0
```

## Privacy

AVA processes audio in memory on your computer. It has no networking code, does not save
recordings, and sends no analytics. Completed transcripts and settings are stored locally in the
app's data directory (`~/.local/share/ava/` on Linux, `%APPDATA%\AVA\` on Windows, Application
Support on macOS). On macOS, diagnostic logs (`subsystem == "local.tinyasr.dictation"`) record
state changes such as permission status and the detected language — never audio or transcript
text.

## Credits and license

- **TinyASR / TinyLID** by [dkaraush](https://github.com/dkaraush/tinyasr), vendored at commit
  [`39021c5`](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b).
  Licensed under GPL-3.0-or-later.
- **Models** (`fa.tzf`, `en-ru-uk.tzf`, `silero_vad.onnx`, `tinylid.bin`) from
  [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) on Hugging Face.
  Silero VAD is used as redistributed in that model repository.
- **Vazirmatn** font by the Vazirmatn Project Authors, licensed under the SIL Open Font License
  1.1 (`desktop/assets/fonts/OFL.txt`). Bundled in the Linux/Windows app for correct Persian
  shaping.
- **AVA** app code and icon are licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE) and
  [upstream/LICENSE](upstream/LICENSE). The Linux/Windows app uses the Rust crates Iced,
  cosmic-text, CPAL, enigo, arboard, global-hotkey, tray-icon, KSNI and others under their
  respective permissive licenses.

AVA is an independent project and is not affiliated with Telegram or the TinyASR authors.

---

## فارسی

**AVA** یک برنامهٔ سبک دیکته برای macOS، لینوکس و ویندوز است. داخل هر فیلد متنی **کلید دیکته**
را نگه دارید (در مک **Fn**، در لینوکس و ویندوز **F8**)، به فارسی یا English صحبت کنید و رها
کنید؛ AVA خودش زبان را تشخیص می‌دهد، با TinyASR متن را می‌نویسد و همان‌جا در محل مکان‌نما تایپ
می‌کند. همه‌چیز **کاملاً آفلاین و روی دستگاه شما** انجام می‌شود؛ صدا به اینترنت فرستاده نمی‌شود
و برنامه هیچ درخواست شبکه‌ای ندارد.

### امکانات

- **تشخیص خودکار فارسی/English** با TinyLID؛ انتخاب دستی فارسی یا English از منوی برنامه و
  بخش تنظیمات در دسترس است.
- **دیکته با نگه داشتن کلید:** در مک **Fn**، در لینوکس و ویندوز **F8** (یا ترکیب‌های
  Ctrl+Alt+Space، Ctrl+Shift+Space و Ctrl+Alt+D).
- **دیکته با کلیک** از همان دکمهٔ شناور جمع‌وجور مک، در پایین وسط صفحه: یک خط کوتاه که با بردن
  نشانگر روی آن به دکمهٔ میکروفون تبدیل می‌شود و هنگام ضبط، دکمهٔ لغو (×)، موج زندهٔ صدا و
  دکمهٔ پایان (✓) را نشان می‌دهد. راست‌کلیک روی آن تاریخچه را باز می‌کند.
- **تاریخچهٔ دیکته** روی همان دستگاه، با کپی یک‌کلیکی، برچسب زبان و نمایش زندهٔ متن.
- **تایپ زنده** (پیش‌فرض در لینوکس/ویندوز با F8): جمله‌های قطعی‌شده همان‌طور که صحبت می‌کنید در
  فیلد فعال تایپ می‌شوند و در پایان، ادامه و اصلاحات متن نهایی چسبانده می‌شود.
- **آفلاین و خصوصی:** تشخیص گفتار، تشخیص زبان و درج متن همه محلی هستند؛ بدون حساب کاربری،
  تلمتری یا ارسال داده.
- **برنامهٔ بومی برای هر سیستم‌عامل:**
  - macOS 14 (Sonoma) یا جدیدتر، یونیورسال `arm64` + `x86_64` — برنامهٔ Swift/AppKit در
    [`app-source/`](app-source).
  - لینوکس `x86_64` و `aarch64` — برنامهٔ Rust/Iced در [`desktop/`](desktop)، با پشتیبانی X11 و
    Wayland.
  - ویندوز ۱۰/۱۱ `x64` — همان برنامهٔ Rust/Iced به‌صورت فایل اجرایی بدون نیاز به نصب.
- **متن‌باز:** با مجوز GPL-3.0-or-later، بر پایهٔ [TinyASR](https://github.com/dkaraush/tinyasr).

### نصب

**macOS**

۱. آخرین فایل **`AVA-<version>.dmg`** را از بخش
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) دانلود کنید.
۲. دی‌ام‌جی را باز کنید، **AVA** را به پوشهٔ **Applications** بکشید و از همان‌جا اجرا کنید.
۳. بار اول این سه دسترسی را فعال کنید: **Microphone** برای ضبط، **Accessibility** برای تایپ در
   فیلد فعال و **Input Monitoring** برای دریافت کلید Fn. هر دسترسی که هنوز داده نشده باشد در
   منوی آیکون میکروفون AVA با لینک مستقیم به تنظیمات سیستم نمایش داده می‌شود.

> **نکتهٔ Gatekeeper:** نسخه‌های مک با گواهی محلی امضا شده‌اند و توسط Apple notarize نشده‌اند.
> اگر macOS اجازهٔ اجرا نداد، روی AVA در Applications راست‌کلیک (یا Control-کلیک) کنید و
> **Open** را بزنید؛ اگر باز هم مسدود شد: `xattr -dr com.apple.quarantine /Applications/AVA.app`

**لینوکس**

۱. فایل **`AVA-1.4.2-linux-x86_64.tar.gz`** (یا `aarch64`) را از
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) یا خروجی‌های آخرین اجرای
   **Desktop (Linux & Windows)** در بخش Actions دانلود کنید.
۲. فایل را استخراج کنید و نصب‌کننده را اجرا کنید:

   ```bash
   tar -xzf AVA-1.4.2-linux-x86_64.tar.gz
   cd AVA-1.4.2-linux-x86_64
   ./install.sh
   ```

   برنامه در `~/.local/lib/ava`، مدل‌ها در `~/.local/lib/ava/resources`، میان‌بر در منوی
   برنامه‌ها و دستور `ava` در `~/.local/bin` نصب می‌شوند. برای تغییر مسیر نصب
   `PREFIX=/some/prefix ./install.sh` را اجرا کنید. حذف برنامه:
   `~/.local/lib/ava/install.sh --uninstall`.
۳. AVA را از منوی برنامه‌ها اجرا کنید یا در ترمینال `ava` را بزنید.
۴. اگر فایل `AVA` را دستی جابه‌جا کردید، پوشهٔ `resources` را کنار آن نگه دارید.

پیش‌نیازها: لینوکس `x86_64` با glibc 2.35 یا جدیدتر (Ubuntu 22.04+، Debian 12+، Fedora 36+)
یا لینوکس `aarch64` با glibc 2.39 یا جدیدتر (Ubuntu 24.04+)؛ کتابخانه‌های `libasound2` و
`libxkbcommon` (در میزکارهای معمول از قبل نصب‌اند)؛ محیط X11 یا Wayland؛ و یک ورودی صوتی
پیش‌فرض (PipeWire، PulseAudio یا ALSA). به GTK، AppIndicator یا Python نیازی نیست.

**ویندوز**

۱. فایل **`AVA-1.4.2-windows-x64.zip`** را از
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) یا خروجی Actions دانلود کنید.
۲. کل فایل zip را در یک پوشه (مثلاً `C:\Tools\AVA`) استخراج کنید.
۳. **`AVA.exe`** را اجرا کنید و پوشهٔ `resources` را کنار آن نگه دارید.
۴. AVA در نوار سیستم (tray) قرار می‌گیرد و پنجرهٔ تاریخچه و کنترل شناور پایین صفحه را نشان
   می‌دهد. راست‌کلیک روی آیکون tray منوی تاریخچه، شروع/توقف، زبان، تایپ زنده و خروج را باز
   می‌کند؛ کلیک چپ تاریخچه را باز می‌کند.

> **نکتهٔ SmartScreen:** نسخه‌های عمومی با گواهی تجاری امضا نشده‌اند. اگر ویندوز پیام
> «Windows protected your PC» را نشان داد، **More info** و سپس **Run anyway** را بزنید.

### استفاده

۱. داخل هر فیلد متنی در هر برنامه‌ای کلیک کنید.
۲. **F8** (لینوکس/ویندوز) یا **Fn** (مک) را نگه دارید و صحبت کنید. هنگام تشخیص زبان، موج صدا با
   صدای شما حرکت می‌کند.
۳. کلید را رها کنید تا متن نهایی تکمیل و در محل مکان‌نما درج شود.

برای ضبط با کلیک، نشانگر را روی خط کوتاه شناور در پایین وسط صفحه ببرید تا به دکمهٔ میکروفون
تبدیل شود و روی آن کلیک کنید (همان رفتار کنترل مک). هنگام ضبط **×** ضبط را لغو می‌کند و **✓**
آن را تمام و متن را درج می‌کند. متن نهایی در **تاریخچهٔ دیکته** ظاهر می‌شود و اگر فیلد اولیه
هنوز فعال باشد همان‌جا درج می‌شود. در هر دو روش، بدون فیلد متن هم می‌توانید دیکته کنید و متن را
زنده در پنجرهٔ تاریخچه ببینید. راست‌کلیک روی دکمهٔ شناور پنجرهٔ **تاریخچهٔ دیکته** را باز می‌کند.

- **تشخیص خودکار** پیش‌فرض است. برای انتخاب دستی زبان، از منوی tray/نوار بالا یا بخش
  **تنظیمات** پنجرهٔ تاریخچه «فارسی» یا «English» را انتخاب کنید؛ «تشخیص خودکار زبان» دوباره به
  حالت خودکار برمی‌گردد.
- اگر کلید را پیش از تصمیم مطمئن رها کنید، AVA بر اساس کل صدای ضبط‌شده زبان محتمل‌تر را انتخاب
  می‌کند.
- **تمرکز هنگام دیکته:** در X11 دکمهٔ شناور یک پنجرهٔ غیرفعال‌کننده (override-redirect) است؛
  کلیک روی آن تمرکز را از ویرایشگر نمی‌گیرد و دکمه بالای Panel در پایین محدودهٔ کاری می‌ماند. در
  ویندوز دکمه شناور موقتاً تمرکز را می‌گیرد؛ AVA پنجرهٔ ویرایشگر را به خاطر می‌سپارد و پیش از
  چسباندن، تمرکز را به آن برمی‌گرداند. برای Wayland بخش «نکته‌های لینوکس و Wayland» را ببینید.
- اگر تا ۳ ثانیه صدایی از میکروفون نرسد، AVA ضبط را متوقف می‌کند و پیام می‌دهد؛ در حالت شنیدن
  گیر نمی‌کند.
- متن نهایی با Ctrl+V درج می‌شود. به‌طور پیش‌فرض AVA متن سادهٔ قبلی کلیپ‌بورد را پس از چسباندن
  موفق برمی‌گرداند (قابل خاموش کردن در تنظیمات). اگر درج ممکن نباشد، متن در تاریخچه و کلیپ‌بورد
  می‌ماند تا با Ctrl+V دستی بچسبانید.
- **تایپ زنده** با کلید F8 فعال است: با قطعی شدن هر جمله، همان بخش در فیلد فعال تایپ می‌شود و
  هنگام رها کردن F8 ادامه و اصلاحات متن نهایی چسبانده می‌شود. با کلیدهای ترکیبی (Ctrl/Alt)
  مدیفایرها هنگام صحبت نگه داشته می‌شوند، بنابراین تایپ زنده غیرفعال است و متن نهایی پس از رها
  کردن کلید چسبانده می‌شود. در دیکته با کلیک نیز متن هنگام زدن «پایان» درج می‌شود.

### نکته‌های لینوکس و Wayland

- **X11:** همهٔ امکانات کار می‌کند: کلید نگه‌داشتنی سراسری، دکمهٔ شناور جمع‌وجور بالای Panel،
  دیکتهٔ کلیکی بدون گرفتن تمرکز از ویرایشگر، تایپ زنده و چسباندن از کلیپ‌بورد.
- **Wayland:** محیط‌های Wayland اجازه نمی‌دهند برنامه‌های معمولی کلید سراسری بگیرند یا پنجرهٔ فعال
  را بخوانند/تغییر دهند. AVA نشست Wayland را تشخیص می‌دهد و به‌جای نشان‌دادن F8 به‌عنوان کلید فعال،
  پیام راهنما نشان می‌دهد؛ کنترل شناور و پنجرهٔ تاریخچه همچنان کار می‌کنند. در دیکتهٔ کلیکی، متن
  نهایی در تاریخچه ذخیره و در کلیپ‌بورد قرار می‌گیرد: «شروع دیکته» را بزنید، صحبت کنید، «پایان» را
  بزنید و سپس در ویرایشگر با Ctrl+V بچسبانید. برای درج مستقیم متن، دیکته را از منوی tray شروع و
  تمام کنید تا تمرکز روی ویرایشگر بماند. اگر محیط از پروتکل صفحه‌کلید مجازی پشتیبانی کند (مثلاً
  wlroots/KDE)، تایپ و چسباندن از همان مسیر انجام می‌شود؛ وگرنه متن در کلیپ‌بورد می‌ماند تا دستی
  بچسبانید. ورود به نشست X11/Xorg (در صورت وجود) همهٔ امکانات، از جمله کلید نگه‌داشتنی سراسری و
  بازگرداندن خودکار تمرکز از کنترل شناور، را فعال می‌کند.
- صدا از دستگاه پیش‌فرض PipeWire/PulseAudio/ALSA گرفته می‌شود و هیچ ضبطی روی دیسک ذخیره
  نمی‌شود. تنظیمات و تاریخچه در `~/.local/share/ava/` هستند.

### ساخت از سورس

مخزن دو رابط کاربری مستقل روی یک موتور مشترک دارد: برنامهٔ Swift در `app-source/` برای macOS و
برنامهٔ Rust/Iced در `desktop/` برای لینوکس و ویندوز. موتور TinyASR/TinyLID در `upstream/`
قرار دارد و تغییر نکرده است.

**macOS**

```bash
xcode-select --install                       # اگر نصب نیست
rustup target add aarch64-apple-darwin x86_64-apple-darwin

git clone https://github.com/ATMasoumi/AVA.git
cd AVA
./scripts/download-models.sh                 # دانلود و بررسی SHA-256 مدل‌ها
./scripts/build.sh                           # خروجی: build/AVA.app (یونیورسال)
open build/AVA.app

ARCHS=arm64 ./scripts/build.sh               # ساخت سریع‌تر فقط برای معماری همین مک
./scripts/package-dmg.sh                     # ساخت dist/AVA-1.4.2.dmg
```

خروجی ساخت، سورس کامل را برای رعایت GPL در `Contents/Resources/Source.tar.gz` قرار می‌دهد.
`scripts/build.sh` از هویت **`TinyASR Local Signing`** استفاده می‌کند؛ با
`CODESIGN_IDENTITY` می‌توان آن را عوض کرد.

**لینوکس**

```bash
sudo apt-get install -y build-essential pkg-config libasound2-dev libxkbcommon-dev
rustup toolchain install 1.101.0 --profile minimal
./scripts/download-models.sh
./scripts/build-linux.sh                     # خروجی: dist/AVA-1.4.2-linux-<arch>.tar.gz
```

**ویندوز**

```powershell
# در Git Bash اگر مدل‌ها هنوز در Resources\ نیستند:
.\scripts\download-models.sh
.\scripts\build-windows.ps1                  # خروجی: dist\AVA-1.4.2-windows-x64.zip
```

**آزمون خودکار و تست‌ها**

```bash
cargo test --manifest-path desktop/Cargo.toml
cargo run --manifest-path desktop/Cargo.toml -- --self-test detect path/to/16k.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test fa path/to/fa.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test en path/to/en.wav
cargo run --manifest-path desktop/Cargo.toml -- --self-test auto path/to/any.wav
```

گردش‌کار [`.github/workflows/desktop.yml`](.github/workflows/desktop.yml) در هر push مرتبط،
بسته‌های لینوکس `x86_64`، لینوکس `aarch64` و ویندوز `x64` را می‌سازد، تست‌ها و اجرای آزمایشی
برنامه را انجام می‌دهد و آن‌ها را به‌عنوان artifact بارگذاری می‌کند. با push برچسب `v*`، همین
بسته‌ها به‌همراه `SHA256SUMS.txt` به GitHub Release پیوست می‌شوند.

### مدل‌ها

مدل‌ها به‌دلیل حجم در Git نگهداری نمی‌شوند و اسکریپت `scripts/download-models.sh` آن‌ها را از
مخزن رسمی TinyASR در Hugging Face می‌گیرد و SHA-256 هر آرشیو را بررسی می‌کند:

| آرشیو | فایل استخراج‌شده | کاربرد |
| --- | --- | --- |
| `fa.tzf.gz` | `fa.tzf` | تشخیص گفتار فارسی |
| `en-ru-uk.tzf.gz` | `en-ru-uk.tzf` | تشخیص گفتار انگلیسی |
| `silero_vad.onnx.gz` | `silero_vad.onnx` | تشخیص فعالیت صوتی |
| `tinylid.bin.gz` | `tinylid.bin` | تشخیص زبان گفتار |

بسته‌های انتشار لینوکس و ویندوز این فایل‌ها را همراه خود دارند و کاربر نهایی نیازی به دانلود
جداگانهٔ مدل‌ها ندارد.

### مجوز

کد AVA و آیکون آن با مجوز **GPL-3.0-or-later** منتشر شده‌اند. TinyASR و TinyLID اثر
[dkaraush](https://github.com/dkaraush/tinyasr) هستند و مدل‌ها از
[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) گرفته شده‌اند.
فونت **Vazirmatn** با مجوز SIL Open Font License 1.1 همراه برنامهٔ لینوکس/ویندوز است. AVA
پروژه‌ای مستقل است و وابستگی به Telegram یا نویسندگان TinyASR ندارد. متن کامل مجوز در
[LICENSE](LICENSE) و [upstream/LICENSE](upstream/LICENSE) موجود است.
