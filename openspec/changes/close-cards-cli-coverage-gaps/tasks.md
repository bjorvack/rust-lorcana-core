# Tasks

## 1. Baseline and scope audit

- [ ] 1.1 Re-run the per-file coverage scan, classify every missed branch line in `lorcana-cards`/`lorcana-cli` as behavior gap or diagnostics plumbing, and record the classification in `docs/testing.md` § Coverage expectations (extending the exemption classes where warranted).

## 2. Migration engine family

- [ ] 2.1 Add tests for legacy parse rejections (`parse_legacy_card_file`) and the schema-version gates in `migrate_card_file`/`migrate_corpus`, asserting the typed diagnostics.
- [ ] 2.2 Add tests for ability-to-printed-line placement (`place_text`, `line_fits`, `match_lines`, `permutations`) covering the placement heuristics and their mismatch errors.
- [ ] 2.3 Add tests for condition-mapping variants (`map_condition`) and single-use selection inlining (`inline_single_use_selections`/`expand`), asserting the migrated AST shapes and condition reports.
- [ ] 2.4 Add corpus-level tests for `migrate_corpus` error aggregation (per-card diagnostics, before/after equality gate).

## 3. CLI command family

- [ ] 3.1 Add a `lorcana-cli` integration harness (`crates/lorcana-cli/tests/`, `CARGO_BIN_EXE_lorcana-cli` + `std::process::Command`) covering command dispatch, flag handling, and error exits for the main subcommands.
- [ ] 3.2 Add tests for `import_set` drift/check arms and `draft` command arms through the harness, asserting exit codes and reported diagnostics.
- [ ] 3.3 Add snapshot-roundtrip coverage for `snapshot.rs` through the harness or the library seam.

## 4. Audit, validation, loader, and status families

- [ ] 4.1 Add tests for the uncovered `semantic.rs` audit classification arms, asserting each classification's reported outcome.
- [ ] 4.2 Add tests for the uncovered `validation.rs` rejection arms and `loader.rs`/`registry.rs`/`format.rs` edges.
- [ ] 4.3 Add tests for the `coverage.rs` evidence-status derivation branches (Pending/Encoded/Verified transitions, malformed matrix entries).

## 5. Exemptions and ratchet

- [ ] 5.1 Verify every remaining uncovered region is a closed family or a named exemption in `docs/testing.md` § Coverage expectations (diagnostics plumbing, structurally uncoverable sub-arms, mid-flight-mutation guards).
- [ ] 5.2 Re-run the coverage scan, ratchet the `codecov.yml` project target to the measured workspace line percentage minus one point, and update `docs/testing.md` § Coverage with the per-family figures.
- [ ] 5.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Revisit a nightly branch-coverage CI job once the line floor has held for a few merges.
