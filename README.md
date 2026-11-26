# rust-lorcana-core

[![CI](https://github.com/bjorvack/rust-lorcana-core/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/bjorvack/rust-lorcana-core/actions/workflows/ci.yml)
[![Code coverage](https://codecov.io/gh/bjorvack/rust-lorcana-core/graph/badge.svg?token=ce421a44-e6f0-48ad-9d88-72be380e291f)](https://codecov.io/gh/bjorvack/rust-lorcana-core)

An unofficial, configuration-driven Disney Lorcana rules engine written in Rust. The project uses a typed RON card schema so game cards can be expressed as composable data instead of card-specific Rust branches.

- **Rules baseline:** current [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf)
- **Initial set scope:** The First Chapter
- **Card format:** strongly typed RON
- **Primary design record:** [`docs/index.md`](docs/index.md)
- **Agent instructions:** [`AGENTS.md`](AGENTS.md)

## Status

This repository currently contains the documented design foundation and quality tooling. Runtime features are added incrementally from that design record.

## Quality gates

Run the full local gate with:

```bash
./scripts/check.sh
```

The gate runs formatting, OpenSpec validation, Clippy, tests, and documentation builds with warnings denied.

CI also runs a coverage job (`cargo llvm-cov`) and uploads the result to Codecov. Coverage is informational only — no thresholds are enforced.

## Legal note

This is an unofficial fan/engineering project and is not affiliated with or endorsed by Disney, Ravensburger, or any official Lorcana organization.
