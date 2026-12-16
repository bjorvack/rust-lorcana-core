# Proposal

## Why

The engine just stabilized through the module split, and `codecov.yml` still treats coverage as informational ("informational during early development") per its own comment. Coverage machinery already runs on every PR (`cargo-llvm-cov` → Codecov in CI), but nothing measures where behavior is untested or enforces a floor — so error/rollback/expiry paths in the core can regress silently, and the split's smaller modules make such gaps easy to spot for the first time.

## What Changes

- Run a per-module coverage scan of `lorcana-core`, rank decision-heavy files by uncovered branches, and classify each gap as a real behavior gap or acceptable noise.
- Add behavior tests for the real gaps found (prioritizing typed-error/rollback paths, duration and replacement expiry, per-player iteration, bag barriers, and `view_for` redaction) — each gap closed by a test that asserts behavior, not line execution.
- Replace the informational Codecov gates with enforced targets for `lorcana-core` (line and branch floor, exemptions for derive-heavy DTO/id/Display plumbing), documented in `docs/testing.md`.

## Capabilities

### New Capabilities

### Modified Capabilities

## Impact

- `crates/lorcana-core/tests/**` (new test files only, no changes to engine source), `codecov.yml`, `docs/testing.md`.
- No engine behavior changes: the loaded registry, public API, and card-content files are untouched; test-only change tracked via `skip_specs`.
- CI runtime grows by the coverage job it already runs; no new services or toolchain requirements (`cargo-llvm-cov` is already the CI tool; locally the rustup shim PATH quirk is documented in `docs/testing.md`).
