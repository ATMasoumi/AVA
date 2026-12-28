# Vendored upstream: TinyASR / TinyLID

- Repository: <https://github.com/dkaraush/tinyasr>
- Commit: [`39021c5372df3d311c9968583c60331e03ab097b`](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b) (2026-12-23)
- License: GPL-3.0-or-later (see `LICENSE` in this directory)
- Vendored paths: `Cargo.toml`, `include/`, `src/` and `README.md`
- Local additions: `Cargo.lock` (contains only the `tinyasr` package; there are no external crate dependencies) so `cargo build --locked --offline` works.

The model weights (`fa.tzf.gz`, `en-ru-uk.tzf.gz`, `silero_vad.onnx.gz` and `tinylid.bin.gz`) are not stored here. `scripts/download-models.sh` fetches them from the upstream model repository, <https://huggingface.co/TelegramMessenger/TinyASR>, and verifies their SHA-256 checksums.
