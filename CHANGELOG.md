# Changelog

## 1.4 — 2026-12-28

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
