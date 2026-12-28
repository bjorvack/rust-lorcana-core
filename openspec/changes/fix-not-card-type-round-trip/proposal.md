# Proposal

## Why

The engine's only kind-exclusion query filter cannot survive its own round
trip. `CardQuery::not_card_type` serializes canonically as
`not_card_type: Some(Item)` (`Serialize` writes `Option<&KindFilter>`), but
the RON field visitor at
`crates/lorcana-core/src/expression/values.rs` (the `not_card_type` arm,
~line 1063) deserializes a bare `KindFilter`, so `card fmt` rewrites any file
carrying the field into a form the engine's own parser rejects:
`error: [parse] Unexpected variant named 'Some' in enum 'KindFilter'`.
Reproduced 2026-12-28 while encoding `rise-of-the-titans`
(`encode-set3-01-actions-damage-and-heal` 3.1/3.2, 4-of-5): no committed card
uses the field, so the gate never noticed.

## What Changes

- Fix the `not_card_type` deserialization to accept the canonical
  `Option<KindFilter>` form the formatter writes; `parse(format(x)) == x`
  for queries carrying the field.
- Capture the bug with a regression test written before the fix (round-trip
  over a query with `not_card_type: Some(..)`, plus a card-file fmt
  round-trip so the formatter's output re-parses).
- Complete `encode-set3-01-actions-damage-and-heal`: re-encode
  `rise-of-the-titans` as the faithful single-pool `Banish` over
  "location or item" using the repaired filter, add its declarative
  scenario, flip it to Verified, and finish that change's open tasks 3.1/3.2.

## Capabilities

- `expression-language`: the query-vocabulary requirement's canonical
  serialization round-trips (delta only if the main spec states the field
  contract explicitly; otherwise the fix is a bug fix with no spec delta,
  recorded via `skip_specs` like the card-data changes).

## Impact

- `crates/lorcana-core/src/expression/values.rs` and its round-trip tests
  (bug fix, no behavior change for existing files).
- `cards/rise-of-the-titans.ron`, `cards/sets/set-3-coverage.ron`,
  `cards/sets/set-3-behavior.ron`, `docs/set-3-status.md`,
  `openspec/changes/encode-set3-01-actions-damage-and-heal/tasks.md`.
