# Proposal

## Why

The close-core-coverage-gaps change lifted `lorcana-core` to 91.2% lines / 79.9% branches and enforced a workspace codecov floor at 88.5% — but the floor is now the binding constraint on every PR, and the remaining drag is concentrated in `lorcana-cards`/`lorcana-cli`, where the uncovered code is real behavior (migration rejections, audit classifications, import/draft command paths), not the defensive tail the core exemptions documented.

## What Changes

- Run a per-file coverage audit of `lorcana-cards` and `lorcana-cli` (measured 2026-12-16: `migrate.rs` 80.4% lines / 60.9% branches, `main.rs` 77.2% lines, `semantic.rs` 73.8% branches, `coverage.rs` 73.4% lines), classify every uncovered region as behavior gap or diagnostics plumbing, and close the behavior gaps with tests at public seams.
- Add a `lorcana-cli` integration-test harness (process-level via `CARGO_BIN_EXE_lorcana-cli`) covering command dispatch, flags, and error exits — no CLI source changes.
- Name the exemption classes found (notably `diagnostics.rs` Display/Debug plumbing) in `docs/testing.md`, and ratchet the codecov project target to the post-closure measurement minus one point.

## Capabilities

### New Capabilities

### Modified Capabilities

## Impact

- `crates/lorcana-cards/tests/**` (new test files), `crates/lorcana-cli/tests/**` (new harness), `docs/testing.md`, `codecov.yml`.
- No source changes to `lorcana-cards`/`lorcana-cli`/`lorcana-core`; test-only change tracked via `skip_specs`. Found defects become separate fix commits with their own regression tests, as in close-core-coverage-gaps.
