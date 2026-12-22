#!/bin/sh
# Cross-builds the Windows x64 release from macOS (or Linux) with MinGW-w64:
#   dist/Rustman-<version>-windows-x64.zip        portable: Rustman.exe + rustman-cli.exe
#   dist/Rustman-<version>-windows-x64-setup.exe  NSIS installer (per-user)
# Needs: rustup, x86_64-w64-mingw32-gcc/windres (brew install mingw-w64),
#        makensis (brew install makensis), zip.
# On Windows itself, `cargo build --release` with the MSVC toolchain gives the
# same two exes in target\release.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=x86_64-pc-windows-gnu
dist=dist
name=Rustman-$version-windows-x64
stage=$dist/windows/$name

for tool in x86_64-w64-mingw32-gcc x86_64-w64-mingw32-windres makensis zip; do
  command -v $tool >/dev/null || { echo "missing $tool (brew install mingw-w64 makensis)" >&2; exit 1; }
done
rustup target add $target >/dev/null
. scripts/release-env.sh
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_PROFILE_RELEASE_STRIP=true
echo "==> cargo build --release --target $target"
cargo build --release --locked --target $target --workspace

echo "==> $stage"
rm -rf "$dist/windows"
mkdir -p "$stage"
cp target/$target/release/rustman.exe "$stage/Rustman.exe"
cp target/$target/release/rustman-cli.exe "$stage/rustman-cli.exe"
check_no_local_paths "$stage/Rustman.exe" "$stage/rustman-cli.exe"
cp packaging/windows/README.txt "$stage/README.txt"
cp LICENSE THIRD_PARTY_NOTICES.txt "$stage/"

zipfile=$dist/$name.zip
rm -f "$zipfile"
(cd "$dist/windows" && zip -q -X -r "../$name.zip" "$name")

setup=$dist/$name-setup.exe
echo "==> $setup"
makensis -V2 -DVERSION="$version" -DSRCDIR="$(pwd)/$stage" -DOUTFILE="$(pwd)/$setup" \
  -DICON="$(pwd)/assets/icon/rustman.ico" packaging/windows/installer.nsi
file "$stage/Rustman.exe" "$stage/rustman-cli.exe" "$setup"
ls -la "$zipfile" "$setup"
