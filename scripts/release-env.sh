# Sourced by release-macos.sh, release-windows.sh and release-linux.sh, from the
# repo root.
# Keeps the build machine's paths (user name, checkout, cargo and rustup
# homes) out of the shipped binaries, where panic locations would embed them.
cargo_home=${CARGO_HOME:-$HOME/.cargo}
sysroot=$(rustc --print sysroot)
repo_root=$(pwd -P)
sep=$(printf '\037')
# rustc uses the last matching prefix, so the most specific ones come last.
remap="--remap-path-prefix=$HOME=/home"
remap="$remap$sep--remap-path-prefix=$cargo_home=/cargo"
remap="$remap$sep--remap-path-prefix=$sysroot=/rust"
remap="$remap$sep--remap-path-prefix=$repo_root=/rustman"
export CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+$CARGO_ENCODED_RUSTFLAGS$sep}$remap"

# check_no_local_paths <binary>...: fail if a build path is still embedded.
check_no_local_paths() {
  for bin in "$@"; do
    for path in "$HOME" "$cargo_home" "$sysroot" "$repo_root"; do
      if LC_ALL=C grep -aqF -- "$path" "$bin"; then
        echo "$bin embeds the local path $path" >&2
        return 1
      fi
    done
  done
}
