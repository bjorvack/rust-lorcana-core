# Tasks

## 1. Probe and design

- [x] 1.1 Prove the gap with an expressiveness probe against the existing expression surface (a fixture attempt encoding "return chosen item with cost equal to or less than this character's {S}" with current vocabulary fails to validate), per the add-engine-primitive skill.
  - Probe: `state::eval::tests::dynamic_cost_filter_tests::probe_the_fixed_cost_bound_cannot_track_a_modified_strength` — the best encoding the committed vocabulary allows bakes Magica's printed {S} 3 into `PrintedCostFilter { op: LessOrEqual, value: 3 }`; with her strength modified +1 this turn the correct CR 4.6.2 reading selects the {cost 4} item (count 2), but the fixed filter answers 1. Red run (kept as evidence):
    `assertion left == right failed: the bound must read the modified strength at selection time — left: 1, right: 2`
  - Why the surface lacks it (the variant's reason to exist): the only card-query cost filter is `PrintedCostFilter { op, value: u8 }`, whose threshold is a constant baked into card data; there is no form whose bound reads a referenced object's current characteristic at selection time.
  - The probe test lives on as `fixed_cost_filter_freezes_its_threshold`, pinning the fixed filter's frozen-threshold semantics.
- [x] 1.2 Choose the additive shape (new filter variant/field; `PrintedCostFilter` stays byte-compatible) and record the decision in the change's design notes, referencing `docs/expression-semantics.md`.
  - Decision: `PrintedCostFilter { op, value: u8 }` is untouched (serde shape, derives, and canonical bytes all unchanged; pinned by `a_fixed_cost_filter_card_reformats_byte_identically`). The dynamic form is a sibling struct `DynamicCostFilter { op: ComparisonOp, of: ReferenceExpr, characteristic: Characteristic }` carried by a sibling field `CardQuery.dynamic_cost: Option<DynamicCostFilter>`, defaulting to `None` and skipped in canonical serialization, so every committed query parses and re-serializes byte-identically. `of` reuses the standard `ReferenceExpr` vocabulary (runtime resolution supports `Source`/`ThisCard`/`Binding`, mirroring `Stat`/`DamageOn` reference reads) and `characteristic` reuses `Characteristic` — no parallel enums. Documented in `docs/expression-semantics.md` § "Dynamic cost filters".

## 2. Implement

- [x] 2.1 Expression type + RON round-trip: the dynamic filter deserializes, validates, and formats; committed data using the fixed filter loads unchanged (fixture test).
  - Type: `crates/lorcana-core/src/expression/values.rs` (`DynamicCostFilter`, `CardQuery::dynamic_cost`, manual serde wiring in `ExplicitQueryForm`, `ExplicitQueryFields`, both `FIELDS` tables, `explicit_query_from_fields`).
  - Fixtures: `crates/lorcana-cards/tests/dynamic_cost_filter_format.rs` — `a_fixed_cost_filter_card_reformats_byte_identically`, `a_dynamic_cost_filter_card_round_trips_through_the_canonical_layout` (both green).
- [x] 2.2 Query evaluation: the filter reads the referenced characteristic at selection time with the standard liveness rules; dissolved-source/binding reads fail loudly with a typed error.
  - `crates/lorcana-core/src/state/eval/query.rs`: `card_matches_query` consults `dynamic_cost` via `dynamic_cost_filter_matches` (exactly-one in-play object through `resolve_value_reference`, then `raw_characteristic_with`); dissolved source → `GameStateError::UnknownObject`, unpopulated/multi-card binding → `GameStateError::UnsupportedValue`. Tests: `dynamic_cost_filter_honors_a_modified_characteristic_bound`, `dynamic_cost_filter_fails_loudly_when_the_referenced_source_is_dissolved`, `dynamic_cost_filter_fails_loudly_on_an_unpopulated_binding` (all green).
- [x] 2.3 Semantic validation: the filter's reference is checked like other query references (binding resolution, source reads in static contexts); unsupported positions fail with a diagnostic.
  - `crates/lorcana-cards/src/semantic.rs` `read_query` runs `read_reference` on `filter.of`, inheriting the scope threading (statics/trigger scopes carry no effect bindings, so dangling bindings diagnose `UnresolvedBinding`; `Source` reads validate everywhere, as in the other query references). Test: `dynamic_cost_filter_references_are_checked_like_other_query_references` (green).
- [x] 2.4 CLI: grammar renderer and `fmt` round-trip the filter; `validate` accepts a card using it.
  - `crates/lorcana-cli/src/grammar_render.rs`: `render_dynamic_cost_filter` renders "with cost equal to or less/more than this character's {sym}" in the descriptor path; the counted-query path refuses the shape rather than dropping it.
  - `crates/lorcana-cli/src/draft.rs`: `dynamic_cost_qualifier` parses the same needle (plus "its player's hand" added to `hand_destination`, Magica's spelling of the bounce destination).
  - Round-trip test: `the_dynamic_cost_qualifier_round_trips_through_the_return_clause` (parse Magica's clause → render → re-parse, green).
  - `cargo run -q -p lorcana-cli -- fmt --check` clean; `cargo run -q -p lorcana-cli -- validate magica-de-spell-thieving-sorceress` → "no unencoded placeholders".
- [x] 2.5 Document the filter in `docs/expression-semantics.md` (CR reference: resolution-time characteristic reads).
  - § "Dynamic cost filters" added after "References to a dissolved source" (CR 1.5.4/4.3.5 printed-cost candidate side, CR 4.6.2 resolution-time bound, loud-failure reference rules), and the `CardQuery` field list mentions both cost-filter forms.

## 3. Machine tests

- [x] 3.1 One test per spec scenario: modified-characteristic bound honored, loud failure on unresolvable reference, fixed-filter byte compatibility, CLI round-trip.
  - Modified bound honored: `dynamic_cost_filter_honors_a_modified_characteristic_bound` (lorcana-core, green).
  - Loud failure: `dynamic_cost_filter_fails_loudly_when_the_referenced_source_is_dissolved` + `dynamic_cost_filter_fails_loudly_on_an_unpopulated_binding` (green).
  - Fixed-filter byte compatibility: `a_fixed_cost_filter_card_reformats_byte_identically` + `fixed_cost_filter_freezes_its_threshold` (green).
  - CLI round-trip: `the_dynamic_cost_qualifier_round_trips_through_the_return_clause` + `a_dynamic_cost_filter_card_round_trips_through_the_canonical_layout` (green).

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
  - Owned by the orchestrator per the batch instructions (the subagent gate is the narrow suite: rustfmt clean, `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean, `cargo test -p lorcana-core/-p lorcana-cards/-p lorcana-cli/-p lorcana-encoding` green, `fmt --check` clean, Magica `validate` clean).
