AVA 1.4.1 — Offline Persian & English Dictation for Windows
===========================================================

Run
---
1. Extract the WHOLE zip to a folder, for example C:\Tools\AVA.
2. Run AVA.exe. Keep the `resources` folder next to AVA.exe.
3. Windows SmartScreen may warn because this community build is not signed with
   a commercial certificate: choose "More info" -> "Run anyway".
4. AVA lives in the notification area (system tray) and shows its history
   window plus the floating control at the bottom of the screen.

Usage
-----
* Click into any text field, HOLD F8, speak Persian or English, then release F8.
  The finished text is pasted at your cursor. With F8 and live typing enabled
  (default), committed sentences are typed while you speak.
* Or use the compact floating pill at the bottom centre of the screen: hover
  the small dash until it becomes a microphone button and click it. While
  recording, click x to discard or the checkmark to finish and insert the text.
  AVA remembers the editor window you were in and gives focus back before
  pasting. Right-click the pill to open history.
* Right-click the tray icon for history, start/stop, language, live typing and
  quit. Left-click it to open history.
* Settings -> choose automatic Persian/English detection or force a language,
  choose the hold hotkey (F8 or Ctrl+Alt+Space / Ctrl+Shift+Space / Ctrl+Alt+D),
  enable/disable live typing, and restore the previous clipboard text after a
  paste. Settings and history are stored in %APPDATA%\AVA\.

Notes
-----
* Live typing only works with the unmodified F8 hold key; Ctrl/Alt chords are
  still held while you speak, so those hotkeys paste the final text on release.
* The final text is pasted with Ctrl+V. By default the previous plain-text
  clipboard is restored after a successful paste (turn this off in Settings to
  keep the full transcript on the clipboard). If insertion fails, the full
  transcript stays on the clipboard for a manual Ctrl+V.
* AVA runs completely offline. It never sends audio or text over the network.

Requirements
------------
* Windows 10 or 11 (x64); no Visual C++ Redistributable or Python is needed
* A microphone and an editable text field
* For building from source: Rust (edition 2024) with the MSVC build tools

فارسی
-----
فایل zip را کامل استخراج کنید و `AVA.exe` را اجرا کنید؛ پوشهٔ `resources` باید
کنار `AVA.exe` بماند. داخل هر فیلد متنی کلید F8 را نگه دارید، صحبت کنید و رها
کنید؛ یا نشانگر را روی خط کوتاه شناور در پایین وسط صفحه ببرید تا دکمهٔ میکروفون
شود و کلیک کنید (× لغو، ✓ پایان و درج). اگر SmartScreen هشدار داد،
«More info» و سپس «Run anyway» را بزنید. تنظیمات و تاریخچه در
`%APPDATA%\AVA` ذخیره می‌شوند و برنامه هیچ ارتباط شبکه‌ای ندارد.
