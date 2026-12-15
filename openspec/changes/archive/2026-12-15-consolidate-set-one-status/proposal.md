# Proposal

## Why

Card status lives in several derived places that have drifted: `set-1-coverage.ron` reports 0 Pending, 164 Authored and 40 Encoded, while generated `set-1-triage.md` reports 34 Pending and 130 Authored. Status and family are free strings (`family: "Healing + Draw/discard + Movement"`). The completeness test `set_one_completeness_reports_outstanding_gaps` is still `#[ignore]`d, and the `tests:` entries are only checked for being non-empty, not for naming a test that exists. The status meanings also contradict the declared completion: the matrix header defines `Authored` as "keyword data complete, behavior tests still outstanding", yet 164 cards are `Authored` while the Set 1 content change is archived as complete. Rerunning `generate-set-one-catalog.py` rewrites `set-1-coverage.ron` wholesale (line 410), discarding hand-added test references and statuses.

## What Changes

- Make the coverage matrix the single status source; remove `set-1-triage.md` and `set-1-drafts.ron` as committed artifacts (the CLI `triage` and `gaps` commands compute from the matrix and card files on demand).
- Replace string `status` with an enum and `family` with a list of enum tags.
- Verify every `tests:` entry resolves to an existing test function; fail otherwise.
- Redefine the statuses so they match what has actually been verified, re-classify all 204 cards, and only then un-ignore the completeness gate.
- Stop committing generated triage and drafts files; set generation moves to `lorcana-cli` in `add-set-import-command`, which never overwrites the matrix.

## Capabilities

### New Capabilities

### Modified Capabilities
- `set-one-catalog`: the coverage-matrix requirement gains typed status/family, resolved test references and an enforced completeness gate.

## Impact

- `cards/sets/set-1-coverage.ron`, `cards/sets/set-1-triage.md`, `cards/sets/set-1-drafts.ron`.
- `crates/lorcana-cards/tests/{set_one_catalog,set_one_drafts}.rs`, `crates/lorcana-cli/src/main.rs`.
- `docs/set-01-scope.md`, `docs/testing.md`.
- Sequencing: after `fix-card-data-text-fidelity`; coordinates with `add-set-import-command`, which replaces the Python scripts.
