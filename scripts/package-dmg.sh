#!/bin/bash
# Build AVA.app and wrap it in a distributable disk image.
#
#   ./scripts/package-dmg.sh [output .dmg path]   (default: dist/AVA-<version>.dmg)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$root/Info.plist")"
dmg="${1:-$root/dist/AVA-$version.dmg}"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

"$root/scripts/build.sh" "$stage/AVA.app"
ln -s /Applications "$stage/Applications"
cp "$root/docs/راهنما و Read Me.txt" "$stage/"

mkdir -p "$(dirname "$dmg")"
rm -f "$dmg"
hdiutil create -ov -format UDZO -fs HFS+ -volname "AVA" -srcfolder "$stage" "$dmg"
hdiutil verify "$dmg"
printf 'Created %s\n' "$dmg"
