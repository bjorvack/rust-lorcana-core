# Docker development environment

The repository's full toolchain is available in a local development
container, so no Rust installation (or Node, wasm-pack, or coverage
tooling) is needed on the host. One image runs everything: the quality
gate, the wasm suite, coverage, and training.

CI stays native (`.github/workflows/ci.yml` installs its own toolchain);
the container is local tooling only and is deliberately not part of CI.

## Quick start

```sh
# Full quality gate (same commands CI runs)
scripts/docker-run.sh ./scripts/check.sh

# Interactive shell for anything else
scripts/docker-run.sh

# Individual commands
scripts/docker-run.sh cargo test -p lorcana-core
scripts/docker-run.sh cargo run -q -p lorcana-cli -- triage
```

The first invocation builds the image automatically (a few minutes; it
downloads the Rust toolchain). Rebuild after changing the `Dockerfile`:

```sh
docker compose build
```

## What is inside

| Component | Pin | Why |
| --- | --- | --- |
| Rust stable | `rust-toolchain.toml` (`rustfmt`, `clippy`) | The gate and builds |
| `llvm-tools-preview` | stable's LLVM | `cargo-llvm-cov` coverage reports |
| `wasm32-unknown-unknown` std | stable | `scripts/check-wasm.sh`, wasm-pack builds |
| wasm-pack | 0.15.2 | The node parity suite (`CHECK_WASM=1`) |
| cargo-llvm-cov | 0.9.4 | Coverage reproduction ([testing.md](testing.md#coverage)) |
| Node | 22.20.0 | `@fission-ai/openspec@2` requires `>= 22.20.0` (the pin CI uses) |
| openspec | `@fission-ai/openspec@2` | `openspec validate --all --strict` in the gate |
| build-essential, pkg-config, python3 | Debian bookworm | Linking, and the `scripts/` generators |

The two Rust tools install as prebuilt release binaries, so image builds
never compile tooling from source. Bump the version `ARG`s at the top of
the `Dockerfile` deliberately — the pins exist to keep local runs
reproducible.

## How it is wired

- `scripts/docker-run.sh` sets `HOST_UID`/`HOST_GID` and runs the command
  via `docker compose run --rm dev`. The entrypoint re-creates a matching
  user in the container, so files written into the repo are owned by the
  host user, never root.
- The repo is bind-mounted at `/work`: edit on the host, run in the
  container, and generated artifacts (for example `runs/` training
  checkpoints, ignored by git) land on the host normally.
- Build output and cargo caches live in named Docker volumes
  (`lorcana_target`, `lorcana_cargo_registry`, `lorcana_cargo_git`) for
  container-local I/O speed. They survive container recreation and image
  rebuilds; the host tree stays free of container artifacts.

Common tasks:

```sh
# Wasm-cleanliness gate + node parity suite inside the same gate
CHECK_WASM=1 scripts/docker-run.sh ./scripts/check.sh

# Coverage (docs/testing.md)
scripts/docker-run.sh cargo llvm-cov --workspace --all-features --lcov --output-path lcov.info

# Training (docs/ai-arena.md; Flex CPU backend, no GPU needed)
scripts/docker-run.sh cargo run --release -p lorcana-nn --bin train -- --help
```

## Caveats and maintenance

- `rustup` itself writes to `RUSTUP_HOME`, which stays root-owned. To add
  a toolchain (for example nightly for the advisory branch-coverage scan
  in [testing.md](testing.md)), run that one command as root:
  `HOST_UID=0 HOST_GID=0 docker compose run --rm dev rustup toolchain install nightly`.
  Such installs persist only in the container's writable layer and are
  lost on recreation.
- Prefer the wrapper (`docker compose run`) over `docker compose exec`:
  `exec` skips the entrypoint and runs as root, which leaves root-owned
  files in the cargo caches. If ownership ever breaks, repair it with
  `HOST_UID=0 HOST_GID=0 docker compose run --rm dev chown -R 1000:1000 /usr/local/cargo`.
- Free disk with `docker compose down` (keeps the named caches) or remove
  the `lorcana_*` volumes for a full reset; a full reset re-downloads
  crates on the next build.
- `target/` on the host (if it ever exists, e.g. from a native install)
  is shadowed by the volume inside the container; the two never mix.
