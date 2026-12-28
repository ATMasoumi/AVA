#!/bin/sh
# AVA Linux installer. Installs into ~/.local by default; set PREFIX to override.
# Usage: ./install.sh            install
#        ./install.sh --uninstall
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ -z "${PREFIX:-}" ] && [ ! -d "$here/share" ] && [ "$(basename -- "$(dirname -- "$here")")" = "lib" ]; then
    # Running the copy installed in <prefix>/lib/ava: uninstall from that prefix.
    prefix=$(CDPATH= cd -- "$here/../.." && pwd)
else
    prefix=${PREFIX:-"$HOME/.local"}
fi
case "$prefix" in
    /*) ;;
    *) prefix="$(pwd)/$prefix" ;;
esac
bindir="$prefix/bin"
libdir="$prefix/lib/ava"
appsdir="$prefix/share/applications"
iconroot="$prefix/share/icons/hicolor/1024x1024/apps"

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bindir/ava" "$appsdir/local.tinyasr.ava.desktop" "$iconroot/local.tinyasr.ava.png"
    rm -rf "$libdir"
    echo "AVA was removed from $prefix."
    exit 0
fi

mkdir -p "$bindir" "$libdir/resources" "$appsdir" "$iconroot"
install -m 0755 "$here/AVA" "$libdir/AVA"
install -m 0755 "$here/install.sh" "$libdir/install.sh"
for file in fa.tzf en-ru-uk.tzf silero_vad.onnx tinylid.bin; do
    if [ ! -f "$here/resources/$file" ]; then
        echo "error: missing resources/$file" >&2
        exit 1
    fi
    cp -f "$here/resources/$file" "$libdir/resources/$file"
done
ln -sf "$libdir/AVA" "$bindir/ava"
cp -f "$here/share/icons/hicolor/1024x1024/apps/local.tinyasr.ava.png" \
      "$iconroot/local.tinyasr.ava.png"
sed -e "s|^Exec=.*|Exec=$libdir/AVA|" \
    -e "s|^TryExec=.*|TryExec=$libdir/AVA|" \
    "$here/share/applications/local.tinyasr.ava.desktop" \
    > "$appsdir/local.tinyasr.ava.desktop"
chmod 0644 "$appsdir/local.tinyasr.ava.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$appsdir" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" >/dev/null 2>&1 || true
fi

cat <<MSG
AVA was installed:
  program:  $libdir/AVA
  command:  $bindir/ava
  menu:     Applications -> AVA
  models:   $libdir/resources

Start AVA from your applications menu or by running: $bindir/ava
Hold F8 to dictate, or click the floating control at the bottom of the screen.
MSG
