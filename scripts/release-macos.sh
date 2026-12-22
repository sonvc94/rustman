#!/bin/sh
# Builds dist/Rustman-<version>-macos-universal.dmg: a universal (arm64 +
# x86_64) Rustman.app, ad-hoc code-signed, plus an Applications link.
# Needs macOS with Xcode command line tools and rustup.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
min_macos=11.0
dist=dist
work=$dist/macos
app=$work/Rustman.app
dmg=$dist/Rustman-$version-macos-universal.dmg

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
. scripts/release-env.sh
export MACOSX_DEPLOYMENT_TARGET=$min_macos
export CARGO_PROFILE_RELEASE_STRIP=true
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  echo "==> cargo build --release --target $t"
  cargo build --release --locked --target $t -p rustman
done

echo "==> $app"
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/rustman" \
  target/aarch64-apple-darwin/release/rustman target/x86_64-apple-darwin/release/rustman
check_no_local_paths "$app/Contents/MacOS/rustman"
sed -e "s/@VERSION@/$version/g" -e "s/@MIN_MACOS@/$min_macos/g" \
  packaging/macos/Info.plist.in > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null
printf 'APPL????' > "$app/Contents/PkgInfo"
cp assets/icon/rustman.icns "$app/Contents/Resources/rustman.icns"
cp LICENSE THIRD_PARTY_NOTICES.txt "$app/Contents/Resources/"
# Ad-hoc signature: no Developer ID, so Gatekeeper still asks on first open
# (right-click > Open, or xattr -dr com.apple.quarantine Rustman.app).
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"

echo "==> $dmg"
stage=$work/dmg
mkdir -p "$stage"
cp -R "$app" "$stage/"
cp LICENSE THIRD_PARTY_NOTICES.txt "$stage/"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname "Rustman $version" -srcfolder "$stage" -fs HFS+ \
  -format UDZO -imagekey zlib-level=9 -ov "$dmg"
rm -rf "$stage"
lipo -archs "$app/Contents/MacOS/rustman"
ls -la "$dmg"
