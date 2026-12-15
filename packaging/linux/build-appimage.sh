#!/usr/bin/env bash
# Build a portable AppImage into dist/ from target/release/starhive.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
ver="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
app="$work/STARHIVE.AppDir"
install -Dm755 target/release/starhive "$app/usr/bin/starhive"
strip "$app/usr/bin/starhive"
install -Dm644 packaging/starhive.desktop "$app/usr/share/applications/starhive.desktop"
install -Dm644 packaging/icons/starhive.png "$app/usr/share/icons/hicolor/512x512/apps/starhive.png"
cp packaging/starhive.desktop "$app/starhive.desktop"
cp packaging/icons/starhive.png "$app/starhive.png"
ln -s starhive.png "$app/.DirIcon"
ln -s usr/bin/starhive "$app/AppRun"
tool="$work/appimagetool"
curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$tool"
mkdir -p dist
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tool" --no-appstream "$app" "dist/STARHIVE-${ver}-x86_64.AppImage"
