#!/usr/bin/env bash
# Build a Fedora RPM into dist/. Run on Fedora with rpmbuild and a Rust toolchain.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
ver="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
cargo build --release --locked
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work"/{SOURCES,SPECS,BUILD,RPMS,SRPMS,BUILDROOT}
cp target/release/starhive packaging/starhive.desktop "$work/SOURCES/"
strip "$work/SOURCES/starhive"
cp packaging/icons/starhive.png "$work/SOURCES/starhive.png"
cp packaging/starhive.spec "$work/SPECS/"
rpmbuild --define "_topdir $work" --define "ver $ver" -bb "$work/SPECS/starhive.spec"
mkdir -p dist
cp "$work"/RPMS/*/*.rpm dist/
ls -l dist/
