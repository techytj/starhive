#!/usr/bin/env bash
# Build a Debian/Ubuntu .deb into dist/ from target/release/starhive.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
ver="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
d="$work/starhive_${ver}_amd64"
install -Dm755 target/release/starhive "$d/usr/bin/starhive"
strip "$d/usr/bin/starhive"
install -Dm644 packaging/starhive.desktop "$d/usr/share/applications/starhive.desktop"
install -Dm644 packaging/icons/starhive.png "$d/usr/share/icons/hicolor/512x512/apps/starhive.png"
mkdir -p "$d/DEBIAN"
cat > "$d/DEBIAN/control" <<CTL
Package: starhive
Version: $ver
Section: games
Priority: optional
Architecture: amd64
Depends: libasound2t64 | libasound2, libudev1, libgl1, libx11-6, libxi6
Maintainer: techytj <31286782+techytj@users.noreply.github.com>
Homepage: https://github.com/techytj/starhive
Description: Neon arcade shoot 'em up
 STARHIVE is an arcade shoot 'em up with swarm, siege, orbit, comet storm,
 gauntlet and boss stages, procedurally rendered sprites, synthesised music
 and full gamepad support.
CTL
mkdir -p dist
dpkg-deb --build --root-owner-group "$d" "dist/starhive_${ver}_amd64.deb"
