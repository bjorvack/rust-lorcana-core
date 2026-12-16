# Design

## Context

Post-closure measurement (2026-12-16, `cargo-llvm-cov --workspace --all-features --branch`, lcov): workspace 89.5% lines / 78.6% branches. The uncovered production code is concentrated in the two non-core crates:

| File | Lines | Branches | Dominant uncovered behavior |
|---|---|---|---|
| `lorcana-cards/src/migrate.rs` | 80.4% | 60.9% | legacy parse rejections, condition-mapping variants, ability-to-printed-line placement (`place_text`/`line_fits`/`match_lines`/`permutations`), single-use selection inlining, corpus error paths, schema-version gates |
| `lorcana-cards/src/semantic.rs` | 91.3% | 73.8% | advisory audit classification arms |
| `lorcana-cards/src/validation.rs` | 89.5% | 77.1% | schema validation rejection arms |
| `lorcana-cards/src/loader.rs`, `coverage.rs` | 76.9% / 73.4% | — | loader rejections; evidence-status derivation (Pending/Encoded/Verified transitions, malformed matrix entries) |
| `lorcana-cli/src/main.rs` | 77.2% | 82.1% | command dispatch, subcommand flags, error exits |
| `lorcana-cli/src/import_set.rs`, `draft.rs`, `snapshot.rs` | 89.9% / 92.1% / 83.0% | 83.6% / 75.0% | import drift/check arms, draft command arms |
| `lorcana-cards/src/diagnostics.rs` | 47.6% | — | `Display`/`Debug` plumbing — diagnostics, not behavior |

`docs/testing.md` already documents that the coverage report excludes `tests.rs` module files and integration-test sources; tests count through the production arms they execute, wherever they live.

## Goals / Non-Goals

**Goals:**
- Close the measured behavior families above with tests through public seams: `migrate_corpus`/`parse_legacy_card_file`/`migrate_card_file` for the migration engine, the audit and validation entry points for `semantic.rs`/`validation.rs`, and process-level CLI runs for `main.rs`/`import_set.rs`/`draft.rs`.
- Document the exemption classes (diagnostics plumbing, uncoverable sub-arms) with named regions in `docs/testing.md`.
- Ratchet the codecov project target to the post-closure measurement minus one point.

**Non-Goals:**
- Any source change to the three crates; found defects become separate fix commits with regression tests (the close-core-coverage-gaps pattern).
- An absolute 90% branch commitment: the close-core-coverage-gaps grind showed the branch tail is dominated by defensive guards and short-circuit sub-arms; this change commits to closing the named behavior families and ratcheting the line floor, with the branch figure documented per family.
- Refactoring `main.rs` dispatch into testable units — process-level testing covers the same arms without touching source.

## Decisions

1. **Test placement follows each crate's existing seam.** `lorcana-cards` gains integration test files under `crates/lorcana-cards/tests/` (alongside `parse.rs`, `validate.rs`) calling the public migration/audit/validation APIs with synthetic legacy fixtures. `lorcana-cli` gains a first integration harness under `crates/lorcana-cli/tests/` driving the compiled binary via `env!("CARGO_BIN_EXE_lorcana-cli")` + `std::process::Command`, asserting exit codes and output; fixtures live in `crates/lorcana-cli/tests/fixtures/`. Alternative considered: refactoring `main.rs` dispatch for unit testability — rejected, source change without behavior gain.

2. **Families close in measured-order, highest yield first**: migration engine (largest gap, real rejections), then CLI command arms, then audit/validation/loader/status families. Each family lands as its own commit with the design-document updates it calls for, per the close-core-coverage-gaps pattern.

3. **Exemptions stay explicit.** `diagnostics.rs` (Display/Debug plumbing) and any structurally uncoverable sub-arms found during the work are named in `docs/testing.md` § Coverage expectations, extending the classes already documented there.

4. **The codecov floor ratchets, it does not jump.** After the families close, re-measure and set the project target to the measured workspace line percentage minus one point. Branch coverage stays advisory with per-family figures recorded in `docs/testing.md`.

## Risks / Trade-offs

- [CLI process tests are slower and coarser than unit tests] → They assert exit codes and output lines only, and the count stays small (one per command family); the fine-grained arms live in the library crates where possible.
- [Migration fixtures can drift from the real legacy format] → Fixtures are synthetic and minimal per docs/testing.md fixture rules; the pinned `research/sets/` snapshots and `import-set --check` remain the format's source of truth.
- [Found defects pause a family mid-task] → The close-core-coverage-gaps pattern applies: fix commit with regression test, family task waits for the fix.

## Open Questions

None — targets are set by re-measurement after the families close, not decided now.
