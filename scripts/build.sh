#!/bin/bash
# Build AVA.app from source.
#
#   ./scripts/build.sh [output .app path]     (default: build/AVA.app)
#
# Environment:
#   RESOURCES_DIR       directory holding model files and AppIcon.icns (default: ./Resources)
#   ARCHS               "arm64 x86_64" (default), or a single architecture such as "arm64"
#   CODESIGN_IDENTITY   signing identity (default: "TinyASR Local Signing" if present, else ad-hoc)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
resources="${RESOURCES_DIR:-$root/Resources}"
app="${1:-$root/build/AVA.app}"
archs="${ARCHS:-arm64 x86_64}"
read -r -a architectures <<< "$archs"

if [[ -z "$app" || "$app" == "/" ]]; then
  printf 'error: invalid output path\n' >&2
  exit 1
fi

required=(fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin AppIcon.icns)
for file in "${required[@]}"; do
  if [[ ! -f "$resources/$file" ]]; then
    printf 'error: missing %s/%s\n' "$resources" "$file" >&2
    if [[ "$file" != "AppIcon.icns" ]]; then
      printf 'Run ./scripts/download-models.sh first.\n' >&2
    fi
    exit 1
  fi
done

for tool in cargo swiftc xcrun; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    printf 'error: %s was not found in PATH\n' "$tool" >&2
    exit 1
  fi
done

build_dir="$(mktemp -d)"
trap 'rm -rf "$build_dir"' EXIT

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/Info.plist" "$app/Contents/"
for file in "${required[@]}"; do
  cp "$resources/$file" "$app/Contents/Resources/"
done
cp "$root/upstream/LICENSE" "$app/Contents/Resources/LICENSE"

slices=()
for arch in "${architectures[@]}"; do
  case "$arch" in
    arm64)  rust_target="aarch64-apple-darwin" ;;
    x86_64) rust_target="x86_64-apple-darwin" ;;
    *)
      printf 'error: unsupported architecture %s (use arm64 or x86_64)\n' "$arch" >&2
      exit 1
      ;;
  esac

  if command -v rustup >/dev/null 2>&1 && ! rustup target list --installed 2>/dev/null | grep -qx "$rust_target"; then
    printf 'error: Rust target %s is not installed. Run:\n  rustup target add %s\n' "$rust_target" "$rust_target" >&2
    exit 1
  fi

  MACOSX_DEPLOYMENT_TARGET=14.0 cargo build \
    --manifest-path "$root/upstream/Cargo.toml" \
    --locked --offline --release --features c-api --target "$rust_target"

  slice="$build_dir/AVA-$arch"
  bridge_object="$build_dir/Bridge-$arch.o"
  xcrun clang -fobjc-arc -target "$arch-apple-macos14.0" \
    -c "$root/app-source/Bridge.m" -o "$bridge_object"
  swiftc -O -swift-version 5 -target "$arch-apple-macos14.0" \
    -import-objc-header "$root/app-source/Bridge.h" \
    "$root"/app-source/*.swift "$bridge_object" \
    "$root/upstream/target/$rust_target/release/libtinyasr.a" \
    -framework Security -framework SystemConfiguration \
    -o "$slice"
  slices+=("$slice")
done

xcrun lipo -create "${slices[@]}" -output "$app/Contents/MacOS/AVA"

# Keep the GPL corresponding source next to the binary, inside the bundle.
# Model weights and build outputs are left out; download-models.sh pins them.
tar -czf "$app/Contents/Resources/Source.tar.gz" -C "$root" \
  --exclude='./upstream/target' \
  --exclude='./desktop/target' \
  --exclude='./.git' \
  --exclude='./.git/*' \
  --exclude='./build' \
  --exclude='./dist' \
  --exclude='./Resources/fa.tzf' \
  --exclude='./Resources/en-ru-uk.tzf' \
  --exclude='./Resources/silero_vad.onnx' \
  --exclude='./Resources/tinylid.bin' \
  --exclude='.DS_Store' \
  .

# A stable signing identity keeps Accessibility, Input Monitoring and
# Microphone grants across rebuilds; ad-hoc signatures change every build and
# make macOS silently drop those permissions.
identity="${CODESIGN_IDENTITY:-TinyASR Local Signing}"
if [[ "$identity" == "-" ]]; then
  codesign --force --sign - "$app"
elif security find-identity -v -p codesigning 2>/dev/null | grep -Fq "\"$identity\""; then
  codesign --force --sign "$identity" "$app"
else
  printf "warning: signing identity '%s' not found; falling back to ad-hoc (permissions reset on each rebuild)\n" "$identity" >&2
  printf '         install that identity in your keychain or pass CODESIGN_IDENTITY=- explicitly\n' >&2
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"

printf 'Built %s (%s)\n' "$app" "$(xcrun lipo -archs "$app/Contents/MacOS/AVA")"
