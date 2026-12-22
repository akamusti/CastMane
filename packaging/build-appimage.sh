#!/bin/bash
# Build CastMane-*.AppImage (x86_64).
# Usage:  ./packaging/build-appimage.sh
# Output: dist/CastMane-<version>-x86_64.AppImage
#
# What gets bundled vs. what stays on the host:
#   INSIDE : the GTK4 `castmane-ui` binary (cargo --release) plus its
#            GTK/glib runtime library closure (ldd), the GTK media
#            module when the build host has one.
#   HOST   : ffmpeg, gst-launch-1.0 (+ pipewiresrc/openh264enc/matroskamux),
#            xdg-desktop-portal ScreenCast backend. Rationale: the Wayland
#            backend streams PipeWire fds from the host portal; a second
#            containerized GStreamer/PipeWire would break that handoff.
#
# Build prerequisite: GTK4 development files on the build host
# (Fedora: sudo dnf install gtk4-devel). The normal .venv is never used.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="$(grep '^version' pyproject.toml | head -1 | cut -d'"' -f2)"
[ -n "$VERSION" ] || VERSION="0.1.0"
ARCH="${ARCH:-x86_64}"
OUT="dist/CastMane-${VERSION}-${ARCH}.AppImage"
CARGO="${CARGO:-cargo}"

echo "==> [1/4] cargo build --release -p castmane-ui"
"$CARGO" build --release --manifest-path rust/Cargo.toml -p castmane-ui
BIN="$ROOT/rust/target/release/castmane-ui"
[ -x "$BIN" ] || { echo "binary not found: $BIN" >&2; exit 1; }

echo "==> [2/4] assemble AppDir"
rm -rf AppDir
mkdir -p AppDir/usr/bin AppDir/usr/lib AppDir/usr/share/applications AppDir/usr/share/icons/hicolor/256x256/apps
cp "$BIN" AppDir/usr/bin/castmane-ui
cp packaging/AppRun AppDir/AppRun
cp packaging/castmane.desktop AppDir/castmane.desktop
cp packaging/castmane.desktop AppDir/usr/share/applications/
cp src/castmane/assets/logo.png AppDir/castmane.png
cp src/castmane/assets/logo.png AppDir/.DirIcon
cp src/castmane/assets/logo.png AppDir/usr/share/icons/hicolor/256x256/apps/castmane.png
cp LICENSE AppDir/ 2>/dev/null || true

# Bundle the binary's library closure (except the glibc set, which must
# come from the host). Soname symlinks are preserved so the loader finds
# both the versioned files and the names recorded in DT_NEEDED.
echo "    bundling library closure"
ldd "$BIN" | grep -oE '/[^ ]+\.so[^ ]*' | sort -u | while read -r lib; do
  base="$(basename "$lib")"
  case "$base" in
    libc.so.*|libpthread.so.*|libdl.so.*|libm.so.*|librt.so.*|ld-linux*.so.*|ld64.so.*)
      continue ;;
  esac
  real="$(readlink -f "$lib")"
  [ -f "$real" ] || continue
  cp -L "$real" "AppDir/usr/lib/$base"
  real_base="$(basename "$real")"
  if [ "$real_base" != "$base" ]; then
    cp -L "$real" "AppDir/usr/lib/$real_base"
  fi
done

# GTK media module (GtkVideo playback) when the build host ships it.
for d in /usr/lib64/gtk-4.0/4.0.0/media /usr/lib/gtk-4.0/4.0.0/media; do
  if [ -d "$d" ]; then
    mkdir -p AppDir/usr/lib/gtk-4.0/4.0.0/media
    cp "$d"/*.so AppDir/usr/lib/gtk-4.0/4.0.0/media/ 2>/dev/null || true
  fi
done

echo "==> [3/4] appimagetool (official AppImage release, downloaded once)"
TOOL="packaging/tools/appimagetool-${ARCH}.AppImage"
if [ ! -x "$TOOL" ]; then
  mkdir -p packaging/tools
  curl -fL -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
  chmod +x "$TOOL"
fi

echo "==> [4/4] build $OUT"
mkdir -p "$(dirname "$OUT")"
rm -f "$OUT"
ARCH="$ARCH" "$TOOL" AppDir "$OUT"
ls -lh "$OUT"
echo "Done. Test: ./$OUT --version (needs host ffmpeg + gstreamer + portal)"
