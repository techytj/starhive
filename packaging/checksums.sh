#!/usr/bin/env bash
# Write SHA256SUMS-<version>.txt for every file on a GitHub release and attach it.
# The in-game updater refuses any download that isn't listed here, so run this (CI
# does) whenever files are added to a release, e.g. after uploading the Android APK.
# Usage: packaging/checksums.sh v1.2.3      (needs gh, logged in)
set -euo pipefail
TAG=${1:?usage: checksums.sh <tag>}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
gh release download "$TAG" ${GH_REPO:+--repo "$GH_REPO"} --dir "$W" --pattern '*' 2>/dev/null || true
rm -f "$W"/SHA256SUMS*
(cd "$W" && sha256sum -- * > "SHA256SUMS-${TAG#v}.txt" && cat "SHA256SUMS-${TAG#v}.txt")
gh release upload "$TAG" ${GH_REPO:+--repo "$GH_REPO"} "$W/SHA256SUMS-${TAG#v}.txt" --clobber
