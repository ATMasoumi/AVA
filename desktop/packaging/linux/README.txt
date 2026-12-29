AVA — Offline Persian & English Dictation for Linux
====================================================

Install
-------
1. Extract this archive somewhere, for example:
     tar -xzf AVA-1.4.1-linux-x86_64.tar.gz
     cd AVA-1.4.1-linux-x86_64
2. Run the installer:
     ./install.sh
   This copies AVA to ~/.local/lib/ava and adds a launcher to your applications
   menu and an `ava` command in ~/.local/bin. Set PREFIX=/some/prefix to install
   elsewhere. Uninstall later with:  ~/.local/lib/ava/install.sh --uninstall
   (or re-run this folder's install.sh --uninstall).
3. Start AVA from your applications menu or run `ava`.
4. Keep the `resources` folder next to the AVA binary if you move it manually.

Usage
-----
* Click into any text field, HOLD F8, speak Persian or English, then release F8.
  The finished text is pasted at your cursor. With F8 and "live typing" enabled
  (default), committed sentences are typed while you speak.
* Or use the compact floating pill at the bottom centre of the screen: hover
  the small dash until it becomes a microphone button and click it. While
  recording, click x to discard or the checkmark to finish and insert the text.
  Right-click the pill to open history. On X11 the pill stays above the panel
  and never takes keyboard focus from your editor.
* The tray icon (StatusNotifierItem) offers history, start/stop, language, live
  typing and quit. Without a tray host, right-click the floating pill for
  history.
* Settings -> choose automatic Persian/English detection or force a language,
  choose the hold hotkey (F8 or Ctrl+Alt+Space / Ctrl+Shift+Space / Ctrl+Alt+D),
  enable/disable live typing, and restore the previous clipboard text after a
  paste. Settings and history are stored in ~/.local/share/ava/.

Session notes
-------------
* X11: everything works, including global F8 hold, the compact pill above the
  panel, and click dictation that keeps focus in the editor.
* Wayland: compositors do not let normal applications grab global hotkeys or
  read/restore the active window. AVA detects Wayland and shows a notice instead
  of pretending F8 is active. The floating control and history window still
  work. Click dictation saves the finished transcript in history and leaves it
  on the clipboard: click Start, speak, click Finish, then press Ctrl+V in your
  editor. To insert directly, start and stop dictation from the tray menu while
  your editor keeps focus. If the compositor supports the virtual-keyboard
  protocol (wlroots/KDE), AVA types and pastes through it; otherwise the
  transcript stays on the clipboard. On KDE/GNOME Wayland, logging into the
  X11/Xorg session (if offered) enables all features, including hold hotkeys.
* Audio uses your default PipeWire/PulseAudio/ALSA input. No audio is recorded
  to disk, and AVA makes no network requests.

Requirements
------------
* Linux x86_64 with glibc 2.35+ (Ubuntu 22.04+, Debian 12+, Fedora 36+) or
  aarch64 with glibc 2.39+ (Ubuntu 24.04+)
* Runtime libraries libasound2 and libxkbcommon (normally present on desktops)
* A running X11 or Wayland desktop session and an input device
* For building from source: Rust (edition 2024), libasound2-dev, libxkbcommon-dev, pkg-config

فارسی
-----
برای نصب، پس از استخراج فایل، داخل پوشهٔ آن دستور `./install.sh` را اجرا کنید؛
AVA در `~/.local/lib/ava` نصب و در منوی برنامه‌ها و دستور `ava` ثبت می‌شود.
داخل هر فیلد متنی کلید F8 را نگه دارید، فارسی یا English صحبت کنید و رها کنید.
یا نشانگر را روی خط کوتاه شناور در پایین وسط صفحه ببرید تا دکمهٔ میکروفون شود و
کلیک کنید؛ هنگام ضبط × لغو می‌کند و ✓ متن را درج می‌کند. همه‌چیز آفلاین است و
تنظیمات و تاریخچه در `~/.local/share/ava` ذخیره می‌شوند.
در نشست Wayland کلید سراسری و بازگرداندن تمرکز در دسترس نیست؛ AVA این را
اطلاع می‌دهد. متن دیکتهٔ کلیکی در تاریخچه و کلیپ‌بورد می‌ماند (با Ctrl+V بچسبانید)
و برای درج مستقیم می‌توانید دیکته را از منوی tray شروع و تمام کنید.
