#!/bin/sh
# Builds every release artifact into dist/ and checksums them:
#   Rustman-<v>-macos-universal.dmg, Rustman-<v>-windows-x64.zip,
#   Rustman-<v>-windows-x64-setup.exe, Rustman-<v>-linux-x86_64.AppImage,
#   Rustman-<v>-linux-amd64.deb, RELEASE_NOTES.md, SHA256SUMS.txt
# Usage: scripts/release.sh [--copy-to <dir>]
# Runs on macOS with Docker running (see README "Release builds" for the tools).
set -eu
cd "$(dirname "$0")/.."
copy_to=
if [ "${1:-}" = "--copy-to" ]; then copy_to=${2:?--copy-to needs a directory}; fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

docker info >/dev/null 2>&1 || { echo "Docker is not running (needed for the Linux build)" >&2; exit 1; }
scripts/gen-notices.py --check
scripts/release-macos.sh
scripts/release-windows.sh
scripts/release-linux.sh

cd dist
cp ../RELEASE_NOTES.md RELEASE_NOTES.md
files="Rustman-$version-macos-universal.dmg Rustman-$version-windows-x64.zip Rustman-$version-windows-x64-setup.exe"
files="$files Rustman-$version-linux-x86_64.AppImage Rustman-$version-linux-amd64.deb"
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
