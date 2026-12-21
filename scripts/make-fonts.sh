#!/bin/sh
# Regenerates the committed Vietnamese fallback fonts under assets/fonts/.
# egui's bundled Ubuntu-Light and Hack lack most Vietnamese letters (ạ, ể, ộ…),
# so src/fonts.rs puts these small Noto subsets right after them. Release
# builds use the committed files; this only has to run to change the subset.
#   NotoSans-Vietnamese.ttf      Noto Sans, Light (wght 300), after Ubuntu-Light
#   NotoSansMono-Vietnamese.ttf  Noto Sans Mono, Regular (wght 400), after Hack
# Needs python3 with fonttools (a throwaway venv is created) and curl.
set -eu
cd "$(dirname "$0")/.."
out=assets/fonts
# google/fonts commit the sources are pinned to.
rev=ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9
base=https://raw.githubusercontent.com/google/fonts/$rev/ofl
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"

python3 -m venv "$tmp/venv"
"$tmp/venv/bin/pip" install -q fonttools
py=$tmp/venv/bin/python

curl -sSfL -o "$tmp/sans.ttf" "$base/notosans/NotoSans%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$tmp/mono.ttf" "$base/notosansmono/NotoSansMono%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$out/Noto-OFL.txt" "$base/notosans/OFL.txt"

# Vietnamese letters (precomposed and the combining marks), plus the dong sign.
unicodes=U+00C0-00C3,U+00C8-00CA,U+00CC-00CD,U+00D2-00D5,U+00D9-00DA,U+00DD
unicodes=$unicodes,U+00E0-00E3,U+00E8-00EA,U+00EC-00ED,U+00F2-00F5,U+00F9-00FA,U+00FD
unicodes=$unicodes,U+0102-0103,U+0110-0111,U+0128-0129,U+0168-0169,U+01A0-01A1,U+01AF-01B0
unicodes=$unicodes,U+0300-0303,U+0306,U+0309,U+031B,U+0323,U+1EA0-1EF9,U+20AB

subset() { # <variable font> <wght> <output>
  "$py" -m fontTools.varLib.instancer -q "$1" wght="$2" wdth=100 -o "$tmp/static.ttf"
  "$py" -m fontTools.subset "$tmp/static.ttf" --unicodes="$unicodes" \
    --layout-features='*' --no-hinting --desubroutinize --output-file="$3"
}
subset "$tmp/sans.ttf" 300 "$out/NotoSans-Vietnamese.ttf"
subset "$tmp/mono.ttf" 400 "$out/NotoSansMono-Vietnamese.ttf"
ls -l "$out"
