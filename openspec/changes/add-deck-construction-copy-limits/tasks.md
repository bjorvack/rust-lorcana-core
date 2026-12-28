# Tasks

## 1. Confirm

- [x] 1.1 Confirm the gap against C1's triage report; discard this change if the vocabulary already exists.
  Confirmed by code inspection: `DeckModification::CopyLimitOverride` exists only as an externally
  populated `FormatRules::card_modifications` entry with no definition-declared data path, and the
  schema has no per-definition limit field. The 2026-12-28 all-sets triage
  (`probe/report.md`) adds 1 further "copies in your deck" finding in set 8.

## 2. Vocabulary

- [x] 2.1 Add the copy-limit field with validation; enforce in legality checks.

## 3. Tests and gate

- [x] 3.1 Deck-legality tests per scenario, then `scripts/docker-run.sh ./scripts/check.sh` green.
  Gate result: openspec validate, rustfmt, clippy `-D warnings`, CLI checks, and the full test
  matrix pass; the only failures are the sanctioned pre-existing `lorcana-nn` `trained_agent`
  stale-artifact tests and the concurrent `add-hand-inkability-modifier` work's in-flight
  intra-doc links in `state/eval/characteristics.rs` (outside this change's scope).
