#!/bin/sh
# Builds every release artifact into dist/ and checksums them:
#   Rustman-<v>-macos-universal.dmg, Rustman-<v>-windows-x64.zip,
#   Rustman-<v>-windows-x64-setup.exe, RELEASE_NOTES.md, SHA256SUMS.txt
# Usage: scripts/release.sh [--copy-to <dir>]
# Runs on macOS (see README "Release builds" for the tools it needs).
set -eu
cd "$(dirname "$0")/.."
copy_to=
if [ "${1:-}" = "--copy-to" ]; then copy_to=${2:?--copy-to needs a directory}; fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

scripts/gen-notices.py --check
scripts/release-macos.sh
scripts/release-windows.sh

cd dist
cp ../RELEASE_NOTES.md RELEASE_NOTES.md
files="Rustman-$version-macos-universal.dmg Rustman-$version-windows-x64.zip Rustman-$version-windows-x64-setup.exe"
shasum -a 256 $files > SHA256SUMS.txt
cat SHA256SUMS.txt
if [ -n "$copy_to" ]; then
  mkdir -p "$copy_to"
  # Rename into place: overwriting a DMG that is mounted would corrupt the
  # volume (and any app running from it); a rename leaves the old file intact.
  for f in $files RELEASE_NOTES.md SHA256SUMS.txt; do
    cp "$f" "$copy_to/.$f.new"
    mv -f "$copy_to/.$f.new" "$copy_to/$f"
  done
  echo "==> copied to $copy_to"
fi
