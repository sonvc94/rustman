#!/bin/sh
# Builds the Linux x86_64 release in an amd64 Ubuntu 22.04 container:
#   dist/Rustman-<version>-linux-x86_64.AppImage  one file, most distributions
#   dist/Rustman-<version>-linux-amd64.deb        Ubuntu 22.04+, Debian 12+
# Needs a running Docker; on Apple Silicon, one that can run amd64 containers.
# RUSTMAN_LINUX_JOBS caps the parallel rustc jobs (default 4, for memory).
# Keeps the image and the two volumes named rustman-linux-release* as a cache.
set -eu
cd "$(dirname "$0")/.."
name=rustman-linux-release
if [ "${1:-}" != "--in-container" ]; then
  docker info >/dev/null 2>&1 || { echo "Docker is not running" >&2; exit 1; }
  rust=$(rustc --version | cut -d' ' -f2)
  echo "==> docker image $name (Rust $rust)"
  docker build --platform linux/amd64 --build-arg RUST_VERSION="$rust" -t $name packaging/linux
  mkdir -p dist
  rm -rf dist/linux
  mkdir dist/linux
  # Distinctive home and checkout paths: the leak check looks for them in the
  # binary, where strings like /root and /src also occur for other reasons.
  docker run --rm --name $name --platform linux/amd64 \
    -e HOME=/home/rustman-build -w /rustman-checkout \
    -v "$(pwd -P):/rustman-checkout:ro" -v "$(pwd -P)/dist:/out" \
    -v $name-target:/target -v $name-registry:/usr/local/cargo/registry \
    -e CARGO_BUILD_JOBS="${RUSTMAN_LINUX_JOBS:-4}" \
    $name scripts/release-linux.sh --in-container
  # The container checked its own paths; this one looks for the host's.
  . scripts/release-env.sh
  check_no_local_paths dist/linux/AppDir/usr/bin/rustman dist/linux/deb/usr/bin/rustman
  ls -la dist/Rustman-*-linux-*
  exit 0
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export CARGO_TARGET_DIR=/target
. scripts/release-env.sh
export CARGO_PROFILE_RELEASE_STRIP=true
echo "==> cargo build --release ($(uname -m))"
cargo build --release --locked --bin rustman
bin=/target/release/rustman
check_no_local_paths $bin
desktop-file-validate packaging/linux/rustman.desktop

# The file tree both packages share: <root>/usr/...
install_tree() {
  install -Dm755 $bin "$1/usr/bin/rustman"
  install -Dm644 packaging/linux/rustman.desktop "$1/usr/share/applications/rustman.desktop"
  for png in assets/icon/hicolor/*.png; do
    s=$(basename "$png" .png)
    install -Dm644 "$png" "$1/usr/share/icons/hicolor/${s}x$s/apps/rustman.png"
  done
  install -Dm644 -t "$1/usr/share/doc/rustman" LICENSE THIRD_PARTY_NOTICES.txt
}

work=$(mktemp -d)
deb=$work/deb
install_tree "$deb"
install -m644 LICENSE "$deb/usr/share/doc/rustman/copyright"
# Linked libraries come from the binary; the ones it loads at run time
# (X11, Wayland, EGL) are listed by hand in control.in.
mkdir -p "$work/shlibs/debian" "$deb/DEBIAN"
touch "$work/shlibs/debian/control"
shlibs=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$deb/usr/bin/rustman" | sed -n 's/^shlibs:Depends=//p')
[ -n "$shlibs" ] || { echo "dpkg-shlibdeps found no dependencies" >&2; exit 1; }
sed -e "s/@VERSION@/$version/" -e "s/@SHLIBS@/$shlibs/" \
  -e "s/@INSTALLED_SIZE@/$(du -sk "$deb/usr" | cut -f1)/" \
  packaging/linux/control.in > "$deb/DEBIAN/control"
debfile=Rustman-$version-linux-amd64.deb
echo "==> $debfile"
dpkg-deb --root-owner-group -Zxz --build "$deb" "/out/$debfile"

app=$work/AppDir
install_tree "$app"
install -m644 /opt/appimage/LICENSE "$app/usr/share/doc/rustman/AppImage-runtime-LICENSE.txt"
install -m644 /usr/share/common-licenses/LGPL-2.1 "$app/usr/share/doc/rustman/"
ln -s usr/bin/rustman "$app/AppRun"
ln -s usr/share/applications/rustman.desktop "$app/rustman.desktop"
cp assets/icon/hicolor/256.png "$app/rustman.png"
ln -s rustman.png "$app/.DirIcon"
appimage=Rustman-$version-linux-x86_64.AppImage
echo "==> $appimage"
# An AppImage is the runtime followed by a squashfs of the AppDir.
mksquashfs "$app" "$work/app.squashfs" -all-root -noappend -no-progress -comp zstd -Xcompression-level 19 >/dev/null
cat /opt/appimage/runtime "$work/app.squashfs" > "/out/.$appimage"
chmod 755 "/out/.$appimage"
mv -f "/out/.$appimage" "/out/$appimage"

cp -a "$deb" "$app" /out/linux/
rm -rf "$work"
