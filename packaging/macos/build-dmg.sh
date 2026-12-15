#!/usr/bin/env bash
# Build a universal (Apple Silicon + Intel) STARHIVE.app inside a .dmg. Run on macOS.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
ver="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
app="$work/dmg/STARHIVE.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/starhive" \
  target/aarch64-apple-darwin/release/starhive target/x86_64-apple-darwin/release/starhive
cp packaging/icons/starhive.icns "$app/Contents/Resources/starhive.icns"
sed "s/@VERSION@/$ver/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
codesign --force --deep -s - "$app"
ln -s /Applications "$work/dmg/Applications"
mkdir -p dist
hdiutil create -volname "STARHIVE" -srcfolder "$work/dmg" -ov -format UDZO "dist/STARHIVE-${ver}-macos-universal.dmg"
