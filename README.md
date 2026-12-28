# AVA — Offline Persian & English Dictation for macOS

[![Latest release](https://img.shields.io/github/v/release/ATMasoumi/AVA?style=flat-square)](https://github.com/ATMasoumi/AVA/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)
![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-black?style=flat-square)
![Architectures: arm64 | x86_64](https://img.shields.io/badge/architectures-arm64%20%7C%20x86__64-lightgrey?style=flat-square)

<img src="Resources/AVA-Icon.png" width="120" alt="AVA app icon">

**AVA** is a small dictation app for macOS. Focus any text field, **hold Fn**, speak in
Persian or English, and release Fn. AVA detects the spoken language automatically, transcribes
your speech with TinyASR, and types the text where your cursor is.

Everything runs **on-device and offline**: the models are bundled in the app, audio never leaves
your Mac, and AVA makes no network requests.

[فارسی](#فارسی) · [Download](https://github.com/ATMasoumi/AVA/releases/latest) · [Build from source](#build-from-source)

---

## Features

- **Automatic Persian/English detection** using TinyLID. Manual `فارسی` / `English` override is
  available from the menu bar.
- **Hold Fn to dictate** in almost any app with a focused text field.
- **Click to dictate** from the control above the Dock. A live waveform responds to your voice.
- **Dictation history** keeps completed transcripts on your Mac for reviewing and copying.
- **Fully offline and private**: speech recognition, language detection and text insertion all
  happen locally. No telemetry, no accounts, no network.
- **Universal macOS app**: Apple Silicon and Intel (`arm64` + `x86_64`), macOS 14 (Sonoma) or
  later.
- **Open source**: GPL-3.0-or-later, built on [TinyASR](https://github.com/dkaraush/tinyasr).

## Install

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

## Usage

1. Click into any editable text field in any app.
2. **Hold Fn** and start speaking. The waveform reacts to your voice as AVA detects the language.
3. Release Fn. AVA finishes the transcript and inserts the final text at the cursor.

To start dictation with a click, hover over the control above the Dock and click the microphone.
Select the checkmark to finish or × to discard the recording. A finished transcript appears
in **Dictation History** and is inserted into the original text field if it is still focused.
With either control, you can dictate without a text field and watch the transcript in the history window.

Details:

- **Automatic detection** is the default. To force a language, choose «فارسی» or «English» from
  the AVA menu-bar menu. «تشخیص خودکار زبان» switches back to automatic.
- If you release Fn before a confident decision, AVA chooses the most likely language from the
  whole recording and transcribes it.
- Switching apps or clicking elsewhere ends Fn dictation to avoid typing into the
  wrong place.
- The menu-bar menu also reports the current status and offers direct links to the
  Microphone, Accessibility and Input Monitoring panes in System Settings.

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
4. If Fn is released before that, AVA picks the higher-scoring language at release. If the
   detector cannot be loaded, it falls back to Persian; manual mode always bypasses detection.

## Build from source

Requirements:

- macOS 14 or later with Xcode Command Line Tools (`xcode-select --install`)
- A Rust toolchain (edition 2024; tested with Cargo 1.101) and both Apple targets:

  ```bash
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```

- `git`, `curl`, `gzip`, `tar` and standard macOS tools

```bash
git clone https://github.com/ATMasoumi/AVA.git
cd AVA

# 1. Fetch the model weights into Resources/ (~75 MB download, SHA-256 verified)
./scripts/download-models.sh

# 2. Build build/AVA.app (universal binary)
./scripts/build.sh

# 3. Run it
open build/AVA.app
```

Useful variations:

```bash
# Build only for this Mac's architecture (faster)
ARCHS=arm64 ./scripts/build.sh

# Also create a distributable disk image in dist/AVA-1.4.dmg
./scripts/package-dmg.sh
```

### Code signing and permissions

macOS ties Accessibility, Input Monitoring and Microphone grants to the app's code signature. A
stable signing identity therefore keeps those grants across rebuilds.

- `scripts/build.sh` uses the keychain identity **`TinyASR Local Signing`** if it exists. That is
  the local self-signed certificate used for the published builds.
- Override it with an env var, for example
  `CODESIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ./scripts/build.sh`, or pass
  `CODESIGN_IDENTITY=-` to force an ad-hoc signature.
- If no identity is available, the script falls back to ad-hoc signing. Because the signature
  then changes on every build, macOS drops the permissions and you must grant them again after
  each rebuild.

The published DMG is not notarized. For wider distribution, sign with a Developer ID and
notarize with `notarytool`.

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

The script verifies the SHA-256 of every archive before unpacking it into `Resources/`. The app
bundle keeps the GPL corresponding source at `Contents/Resources/Source.tar.gz`.

## Project structure

```text
.
├── app-source/              Swift sources for the macOS app
│   ├── main.swift           App lifecycle, menus, Fn handling, dictation flow
│   ├── Recognition.swift    TinyASR + TinyLID wrappers, microphone, PCM conversion
│   ├── TextTarget.swift     Accessibility-based insertion into the focused field
│   ├── FnHID.swift          HID fallback for Fn events
│   ├── ListeningFeedback.swift  Floating dictation control, waveform and sounds
│   ├── DictationHistory.swift   Local transcript history and window
│   └── Bridge.h             Bridging header for tinyasr.h / tinylid.h
├── upstream/                Vendored TinyASR + TinyLID Rust/C library (see upstream/UPSTREAM.md)
├── scripts/
│   ├── download-models.sh   Fetch + verify model files
│   ├── build.sh             Build AVA.app and embed Source.tar.gz
│   ├── package-dmg.sh       Build AVA.app and create a DMG
│   └── draw-icon.swift      Renders the original microphone icon
├── Resources/               AppIcon.icns, AVA-Icon.png; downloaded models land here
├── docs/                    Bilingual DMG guide
├── Info.plist               Bundle metadata
├── CHANGELOG.md
└── LICENSE                  GPL-3.0
```

## Privacy

AVA processes audio in memory on your Mac. It has no networking code, does not save recordings,
and sends no analytics. Diagnostic logs (`subsystem == "local.tinyasr.dictation"`) record state
changes such as permission status and the detected language — never audio or transcript text.

## Credits and license

- **TinyASR / TinyLID** by [dkaraush](https://github.com/dkaraush/tinyasr), vendored at commit
  [`39021c5`](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b).
  Licensed under GPL-3.0-or-later.
- **Models** (`fa.tzf`, `en-ru-uk.tzf`, `silero_vad.onnx`, `tinylid.bin`) from
  [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) on Hugging Face.
  Silero VAD is used as redistributed in that model repository.
- **AVA** app code and icon are licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE) and
  [upstream/LICENSE](upstream/LICENSE).

AVA is an independent project and is not affiliated with Telegram or the TinyASR authors.

---

## فارسی

**AVA** یک برنامهٔ سبک دیکته برای macOS است. داخل هر فیلد متنی **Fn را نگه دارید**،
به فارسی یا English صحبت کنید و رها کنید؛ AVA خودش زبان را تشخیص می‌دهد، با TinyASR متن را
می‌نویسد و همان‌جا در محل مکان‌نما تایپ می‌کند. همه‌چیز **کاملاً آفلاین و روی مک شما** انجام
می‌شود؛ صدا به اینترنت فرستاده نمی‌شود و برنامه هیچ درخواست شبکه‌ای ندارد.

### امکانات

- **تشخیص خودکار فارسی/English** با TinyLID؛ انتخاب دستی فارسی یا English هم از منوی نوار بالا
  در دسترس است.
- **دیکته با نگه داشتن Fn** در هر برنامه‌ای که فیلد متنی فعال دارد.
- **دیکته با کلیک** از کنترل شناور بالای Dock، همراه با موج زندهٔ صدا.
- **تاریخچهٔ دیکته** برای دیدن و کپی کردن متن‌های تکمیل‌شده روی مک.
- **آفلاین و خصوصی:** تشخیص گفتار، تشخیص زبان و تایپ همه محلی هستند؛ بدون حساب کاربری،
  تلمتری یا ارسال داده.
- **برنامهٔ یونیورسال:** Apple Silicon و Intel، روی macOS 14 (Sonoma) یا جدیدتر.
- **متن‌باز:** با مجوز GPL-3.0-or-later، بر پایهٔ TinyASR.

### نصب

۱. آخرین فایل **`AVA-<version>.dmg`** را از بخش
   [Releases](https://github.com/ATMasoumi/AVA/releases/latest) دانلود کنید.
۲. دی‌ام‌جی را باز کنید، **AVA** را به پوشهٔ **Applications** بکشید و از همان‌جا اجرا کنید.
۳. بار اول این سه دسترسی را فعال کنید:
   - **Microphone** برای ضبط دیکته
   - **Accessibility** برای تایپ متن در فیلد فعال
   - **Input Monitoring** برای دریافت کلید Fn
۴. روی آیکون میکروفون AVA در نوار بالا کلیک کنید؛ هر دسترسی که هنوز داده نشده باشد همان‌جا
   با لینک مستقیم به تنظیمات سیستم نمایش داده می‌شود.

> **نکتهٔ Gatekeeper:** نسخه‌های منتشرشده با گواهی محلی امضا شده‌اند و توسط Apple notarize
> نشده‌اند. اگر macOS در مک دیگری اجازهٔ اجرا نداد، روی AVA در Applications راست‌کلیک (یا
> Control-کلیک) کنید و **Open** را بزنید. اگر باز هم مسدود شد:
>
> ```bash
> xattr -dr com.apple.quarantine /Applications/AVA.app
> ```

### استفاده

۱. داخل هر فیلد متنی در هر برنامه‌ای کلیک کنید.
۲. **Fn را نگه دارید** و صحبت کنید. هنگام تشخیص زبان، موج صدا با صدای شما حرکت می‌کند.
۳. Fn را رها کنید تا متن نهایی تکمیل و در محل مکان‌نما درج شود.

برای ضبط با کلیک، نشانگر را روی کنترل بالای Dock ببرید و روی میکروفون کلیک کنید. علامت ✓ ضبط
را تمام می‌کند و × آن را لغو می‌کند. متن نهایی در تاریخچه ظاهر می‌شود و اگر فیلد اولیه هنوز
فعال باشد، همان‌جا هم درج می‌شود. در هر دو روش، بدون فیلد متن هم می‌توانید دیکته کنید و متن را
هنگام تشخیص در پنجرهٔ تاریخچه ببینید.

- تشخیص خودکار پیش‌فرض است. برای انتخاب دستی زبان، از منوی نوار بالا «فارسی» یا «English» را
  انتخاب کنید؛ «تشخیص خودکار زبان» دوباره به حالت خودکار برمی‌گردد.
- اگر پیش از تصمیم مطمئن، Fn را رها کنید، AVA بر اساس کل صدای ضبط‌شده زبان محتمل‌تر را انتخاب
  می‌کند.
- با عوض کردن برنامه یا کلیک روی جای دیگر، دیکتهٔ Fn متوقف می‌شود تا متن در جای اشتباه تایپ
  نشود.

### ساخت از سورس

پیش‌نیازها: macOS 14 یا جدیدتر، Xcode Command Line Tools، و Rust با هر دو هدف Apple:

```bash
xcode-select --install                       # اگر نصب نیست
rustup target add aarch64-apple-darwin x86_64-apple-darwin

git clone https://github.com/ATMasoumi/AVA.git
cd AVA
./scripts/download-models.sh                 # دانلود و بررسی SHA-256 مدل‌ها (~۷۵ مگابایت)
./scripts/build.sh                           # خروجی: build/AVA.app
open build/AVA.app

ARCHS=arm64 ./scripts/build.sh               # ساخت سریع‌تر فقط برای معماری همین مک
./scripts/package-dmg.sh                     # ساخت dist/AVA-1.4.dmg
```

مدل‌ها به‌دلیل حجم در Git نگهداری نمی‌شوند و اسکریپت دانلود آن‌ها را از مخزن رسمی
TinyASR در Hugging Face می‌گیرد و checksum آن‌ها را بررسی می‌کند. خروجی ساخت، سورس کامل را
برای رعایت GPL در `Contents/Resources/Source.tar.gz` داخل برنامه قرار می‌دهد.

### مجوز

کد AVA و آیکون آن با مجوز **GPL-3.0-or-later** منتشر شده‌اند. TinyASR و TinyLID اثر
[dkaraush](https://github.com/dkaraush/tinyasr) هستند و مدل‌ها از
[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) گرفته شده‌اند.
AVA پروژه‌ای مستقل است و وابستگی به Telegram یا نویسندگان TinyASR ندارد. متن کامل مجوز در
[LICENSE](LICENSE) و [upstream/LICENSE](upstream/LICENSE) موجود است.
