#!/bin/bash
# Build AVA for Linux and assemble a self-contained tar.gz package.
#
# Requirements: Rust (edition 2024), C compiler, pkg-config, libasound2-dev, libxkbcommon-dev.
# Usage:
#   ./scripts/build-linux.sh
#   TARGET=aarch64-unknown-linux-gnu ARCH_LABEL=aarch64 ./scripts/build-linux.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/desktop/Cargo.toml" | head -1)"
target_dir="${CARGO_TARGET_DIR:-$root/desktop/target}"
target="${TARGET:-}"
if [[ -n "$target" ]]; then
  arch="${ARCH_LABEL:-${target%%-*}}"
  bin="$target_dir/$target/release/ava"
  cargo_target=(--target "$target")
else
  arch="${ARCH_LABEL:-$(uname -m)}"
  bin="$target_dir/release/ava"
  cargo_target=()
fi
resources="${RESOURCES_DIR:-$root/Resources}"

for file in fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin; do
  if [[ ! -f "$resources/$file" ]]; then
    echo "[..] models are missing; fetching them first"
    RESOURCES_DIR="$resources" "$root/scripts/download-models.sh"
    break
  fi
done

echo "[..] building AVA desktop ($arch)"
cargo build --manifest-path "$root/desktop/Cargo.toml" --release --locked "${cargo_target[@]}"

stage="$root/build/linux/AVA-$version-linux-$arch"
rm -rf "$stage"
mkdir -p "$stage/resources"
install -m 0755 "$bin" "$stage/AVA"
for file in fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin; do
  cp "$resources/$file" "$stage/resources/$file"
done
cp -R "$root/desktop/packaging/linux/." "$stage/"
cp "$root/LICENSE" "$stage/LICENSE"
cp "$root/desktop/assets/fonts/OFL.txt" "$stage/OFL-Vazirmatn.txt"
chmod +x "$stage/install.sh"

mkdir -p "$root/dist"
archive="$root/dist/AVA-$version-linux-$arch.tar.gz"
echo "[..] packaging $archive"
tar -czf "$archive" -C "$root/build/linux" "AVA-$version-linux-$arch"
ls -lh "$archive"
