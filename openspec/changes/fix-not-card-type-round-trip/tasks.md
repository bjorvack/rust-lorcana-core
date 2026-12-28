# Tasks

## 1. Reproduce

- [ ] 1.1 Failing test first: a round-trip test asserting a query with `not_card_type: Some(..)` parses back from its canonical serialized form, and a card-file `fmt` round-trip carrying the field, both red on the committed visitor.

## 2. Fix

- [ ] 2.1 Fix the `not_card_type` field visitor in `crates/lorcana-core/src/expression/values.rs` to deserialize the canonical `Option<KindFilter>` form; `parse(format(x)) == x` holds and both repro tests go green.

## 3. Complete the blocked card

- [ ] 3.1 Re-encode `rise-of-the-titans` as the faithful single-pool `Banish` over "location or item" via the repaired filter; add its declarative scenario to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip `rise-of-the-titans` to Verified with `scenario::rise-of-the-titans` evidence; finish `encode-set3-01-actions-damage-and-heal` tasks 3.1/3.2 (5 of 5); regenerate `docs/set-3-status.md`.

## 4. Gate

- [ ] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
