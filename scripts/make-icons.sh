#!/bin/sh
# Regenerates the committed icon files under assets/icon/ (macOS only:
# needs swift, sips, iconutil). Release builds use the committed files, so
# this only has to run when the design in scripts/make-icon.swift changes.
#   rustman.png   1024 px, macOS icon grid (source of rustman.icns)
#   rustman.icns  macOS bundle icon
#   rustman.ico   Windows exe icon, 16-256 px
#   window.png    256 px, the window/taskbar icon loaded by src/main.rs
#   hicolor/      <size>.png, the Linux desktop icons, 16-512 px
set -eu
cd "$(dirname "$0")/.."
out=assets/icon
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
swift scripts/make-icon.swift "$out/rustman.png" 100
swift scripts/make-icon.swift "$tmp/full.png" 24

set=$tmp/rustman.iconset
mkdir "$set"
for s in 16 32 128 256 512; do
  sips -z $s $s "$out/rustman.png" --out "$set/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d "$out/rustman.png" --out "$set/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o "$out/rustman.icns"

for s in 16 24 32 48 64 128 256; do
  sips -z $s $s "$tmp/full.png" --out "$tmp/ico_$s.png" >/dev/null
done
cp "$tmp/ico_256.png" "$out/window.png"
mkdir -p "$out/hicolor"
for s in 16 24 32 48 64 128 256 512; do
  sips -z $s $s "$tmp/full.png" --out "$out/hicolor/$s.png" >/dev/null
done
# ICO with PNG-compressed entries (supported since Windows Vista).
python3 -I - "$out/rustman.ico" "$tmp"/ico_16.png "$tmp"/ico_24.png "$tmp"/ico_32.png \
  "$tmp"/ico_48.png "$tmp"/ico_64.png "$tmp"/ico_128.png "$tmp"/ico_256.png <<'PY'
import struct, sys
out, files = sys.argv[1], sys.argv[2:]
blobs = [open(f, "rb").read() for f in files]
head = struct.pack("<HHH", 0, 1, len(blobs))
offset = 6 + 16 * len(blobs)
entries = b""
for b in blobs:
    w, h = struct.unpack(">II", b[16:24])
    entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(b), offset)
    offset += len(b)
open(out, "wb").write(head + entries + b"".join(blobs))
PY
ls -la "$out"
