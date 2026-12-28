# Tasks

## 1. Reproduce

- [x] 1.1 Failing test first: a round-trip test asserting a query with `not_card_type: Some(..)` parses back from its canonical serialized form, and a card-file `fmt` round-trip carrying the field, both red on the committed visitor. (Red evidence: `crates/lorcana-cards/tests/selectors.rs::not_card_type_round_trips_through_the_canonical_option_form` failed with `NoSuchEnumVariant { found: "Some", outer: Some("KindFilter") }`; `crates/lorcana-cards/src/format.rs::a_card_carrying_not_card_type_survives_the_fmt_round_trip` failed with `[parse] Unexpected variant named 'Some' in enum 'KindFilter'`.)

## 2. Fix

- [x] 2.1 Fix the `not_card_type` field visitor in `crates/lorcana-core/src/expression/values.rs` to deserialize the canonical `Option<KindFilter>` form; `parse(format(x)) == x` holds and both repro tests go green. (The sibling optional-query fields already deserialize via inferred `Option<T>` targets; the visitor arm wrapped `next_value()?` in an extra `Some(..)`, forcing a bare `KindFilter`. The serializer side was correct — the canonical form for optional query fields is the `Option` wrapper, matching `classifications`/`name`/etc.)

## 3. Complete the blocked card

- [x] 3.1 Re-encode `rise-of-the-titans` as the faithful single-pool `Banish` over "location or item" via the repaired filter; add its declarative scenario to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only). (One Exactly(1) selection over Play, `card_type: Any` + `not_card_type: Some(Character)` — in play the only kinds are characters, items, and locations, so the pool is exactly locations ∪ items; `KindFilter` has no union filter. Scenario chooses the opposing location; the item and the character survive. `every_committed_scenario_holds` passes.)
- [x] 3.2 Flip `rise-of-the-titans` to Verified with `scenario::rise-of-the-titans` evidence; finish `encode-set3-01-actions-damage-and-heal` tasks 3.1/3.2 (5 of 5); regenerate `docs/set-3-status.md`. (Set 3 is now 111 Verified / 1 Encoded.)

## 4. Gate

- [ ] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
