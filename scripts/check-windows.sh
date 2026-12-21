#!/bin/sh
# Type-check Rustman for Windows from macOS without a MinGW toolchain.
# ring (rustls crypto) compiles a little C; Apple clang can target
# x86_64-pc-windows-gnu once ring is told not to use the host libc headers.
set -eu
rustup target add x86_64-pc-windows-gnu >/dev/null
export CC_x86_64_pc_windows_gnu="${CC_x86_64_pc_windows_gnu:-clang}"
export AR_x86_64_pc_windows_gnu="${AR_x86_64_pc_windows_gnu:-$(command -v llvm-ar || echo /usr/bin/ar)}"
export CFLAGS_x86_64_pc_windows_gnu="${CFLAGS_x86_64_pc_windows_gnu:--DRING_CORE_NOSTDLIBINC}"
# build.rs embeds the exe icon with windres (MinGW-w64); skip it if absent.
command -v x86_64-w64-mingw32-windres >/dev/null || export RUSTMAN_SKIP_WINDOWS_RESOURCES=1
exec cargo check --target x86_64-pc-windows-gnu "$@"
