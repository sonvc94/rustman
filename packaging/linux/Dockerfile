# Build image of scripts/release-linux.sh. Ubuntu 22.04 is the oldest supported
# distribution: the binary needs no newer glibc than the one it is linked with.
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl desktop-file-utils file squashfs-tools xz-utils zstd \
    && rm -rf /var/lib/apt/lists/*
ARG RUST_VERSION
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal \
      --default-toolchain "$RUST_VERSION" -c clippy -c rustfmt
# The static AppImage runtime, pinned: https://github.com/AppImage/type2-runtime
ARG RUNTIME_TAG=20251108
ARG RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
RUN mkdir -p /opt/appimage && cd /opt/appimage \
    && curl -fsSLo runtime "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_TAG/runtime-x86_64" \
    && echo "$RUNTIME_SHA256  runtime" | sha256sum -c - \
    && curl -fsSLo LICENSE "https://raw.githubusercontent.com/AppImage/type2-runtime/$RUNTIME_TAG/LICENSE"
