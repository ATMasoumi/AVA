#!/bin/bash
# Download the TinyASR / TinyLID model files needed to build AVA.
# Files are verified against the SHA-256 of the upstream archives.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
resources="${RESOURCES_DIR:-$root/Resources}"
base="https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$resources"

fetch() {
  local archive="$1" output="$2" expected="$3"
  local target="$resources/$output"

  if [[ -f "$target" ]]; then
    printf '[ok] %s already present\n' "$output"
    return
  fi

  printf '[..] downloading %s\n' "$archive"
  curl -fL --retry 3 --retry-delay 2 --progress-bar -o "$work/$archive" "$base/$archive"

  local actual
  if command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$work/$archive" | awk '{print $1}')"
  else
    actual="$(sha256sum "$work/$archive" | awk '{print $1}')"
  fi
  if [[ "$actual" != "$expected" ]]; then
    printf 'error: checksum mismatch for %s\n  expected %s\n  got      %s\n' \
      "$archive" "$expected" "$actual" >&2
    exit 1
  fi

  gzip -dc "$work/$archive" > "$target.tmp"
  mv "$target.tmp" "$target"
  rm -f "$work/$archive"
  printf '[ok] %s\n' "$output"
}

fetch fa.tzf.gz        fa.tzf         88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f
fetch en-ru-uk.tzf.gz  en-ru-uk.tzf   5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53
fetch silero_vad.onnx.gz silero_vad.onnx 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13
fetch tinylid.bin.gz   tinylid.bin    40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876

printf '\nModels are ready in %s\n' "$resources"
