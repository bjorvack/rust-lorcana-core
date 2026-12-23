# syntax=docker/dockerfile:1

# Development image for rust-lorcana-core (docs/docker.md): everything the
# quality gate, the wasm suite, coverage, and the training workflow need,
# so no host Rust installation is required. CI stays native; this image is
# local tooling only.
#
# Pins are bumped deliberately: openspec@2 requires node >= 22.20.0, and the
# wasm/coverage tools are prebuilt release binaries so image builds never
# compile Rust tooling from source.

FROM debian:bookworm-slim

ARG DEBIAN_FRONTEND=noninteractive

ARG NODE_VERSION=22.20.0
ARG WASM_PACK_VERSION=0.15.2
ARG CARGO_LLVM_COV_VERSION=0.9.4

# Rust lives under /usr/local so every user can read it. The entrypoint
# chowns CARGO_HOME to the runtime user because cargo locks and writes
# there; the compose file mounts the registry caches as named volumes.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        bash \
        build-essential \
        ca-certificates \
        curl \
        git \
        gosu \
        pkg-config \
        python3 \
        xz-utils \
    && rm -rf /var/lib/apt/lists/*

# Node 22 from the official tarball: Debian's nodejs is far below the
# >= 22.20.0 floor of @fission-ai/openspec@2 (the pin CI uses).
RUN set -eu; \
    case "$(dpkg --print-architecture)" in \
        amd64) NODE_ARCH=x64 ;; \
        arm64) NODE_ARCH=arm64 ;; \
        *) echo "unsupported architecture: $(dpkg --print-architecture)" >&2; exit 1 ;; \
    esac; \
    curl -fsSL "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-${NODE_ARCH}.tar.xz" \
        | tar -xJ --strip-components=1 -C /usr/local; \
    node --version; npm --version

# Stable toolchain as pinned by rust-toolchain.toml (rustfmt + clippy),
# plus llvm-tools-preview for cargo-llvm-cov and the wasm32 std for the
# wasm-cleanliness gate and wasm-pack.
RUN curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path \
    && rustup component add rustfmt clippy llvm-tools-preview \
    && rustup target add wasm32-unknown-unknown \
    && rustc --version && cargo --version

# Prebuilt tool binaries from their GitHub releases (extract-and-find keeps
# this robust against archive layout differences).
RUN set -eu; \
    case "$(dpkg --print-architecture)" in \
        amd64) TOOL_ARCH=x86_64 ;; \
        arm64) TOOL_ARCH=aarch64 ;; \
        *) echo "unsupported architecture: $(dpkg --print-architecture)" >&2; exit 1 ;; \
    esac; \
    mkdir -p /tmp/wasm-pack /tmp/cargo-llvm-cov; \
    curl -fsSL "https://github.com/wasm-bindgen/wasm-pack/releases/download/v${WASM_PACK_VERSION}/wasm-pack-v${WASM_PACK_VERSION}-${TOOL_ARCH}-unknown-linux-musl.tar.gz" \
        | tar -xz -C /tmp/wasm-pack; \
    find /tmp/wasm-pack -type f -name wasm-pack -exec install -m 0755 {} /usr/local/cargo/bin/wasm-pack \;; \
    rm -rf /tmp/wasm-pack; \
    curl -fsSL "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v${CARGO_LLVM_COV_VERSION}/cargo-llvm-cov-${TOOL_ARCH}-unknown-linux-gnu.tar.gz" \
        | tar -xz -C /tmp/cargo-llvm-cov; \
    find /tmp/cargo-llvm-cov -type f -name cargo-llvm-cov -exec install -m 0755 {} /usr/local/cargo/bin/cargo-llvm-cov \;; \
    rm -rf /tmp/cargo-llvm-cov; \
    wasm-pack --version; cargo llvm-cov --version

# OpenSpec, pinned to the same major line as CI (.github/workflows/ci.yml).
RUN npm install --global @fission-ai/openspec@2 \
    && openspec --version

COPY docker/entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod 0755 /usr/local/bin/entrypoint.sh

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
CMD ["bash"]
