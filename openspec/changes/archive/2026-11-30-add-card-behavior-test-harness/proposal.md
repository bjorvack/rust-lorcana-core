# Proposal

## Why

Set 1 now has 128 definitions marked `Authored`, but `Authored` only means typed mechanics are present. It does not prove that the engine executes those mechanics correctly. Current card behavior tests are hand-written, repetitive, and concentrated on a few cards, so broad coverage would be slow and inconsistent without a reusable way to arrange game state, drive card behavior, and compare semantically relevant results.

## What Changes

- Add a reusable card-behavior scenario harness for integration tests using the real Set 1 catalog.
- Provide explicit builders for arranging players, zones, in-play objects, readiness, damage, drying state, inkwell contents, lore, active player, and other test-relevant state.
- Provide behavior drivers for static abilities, triggered abilities, activated abilities, and action effects, including deterministic answers to pending choices where required.
- Add normalized semantic state assertions covering zones, object state, lore, effective characteristics, keywords, modifiers, rejection outcomes, and selected event provenance.
- Keep full-state or golden snapshots optional and subordinate to focused behavioral assertions; raw `GameState` equality is not the default because instance identity, setup noise, visibility internals, and ordering details make it brittle.
- Migrate representative existing Set 1 behavior tests into the harness and use the harness for newly authored cards in behavior-family batches.
- Update testing documentation and coverage-matrix expectations so `Authored` remains distinct from behavior-tested completion.

## Capabilities

### New Capabilities

- `card-behavior-testing`: reusable test-scenario construction, behavior execution, deterministic choice handling, semantic state assertions, and card-behavior coverage conventions for catalog-backed tests.

### Modified Capabilities

None. The change does not alter gameplay semantics, card schema, engine APIs, or rules behavior; it adds test infrastructure and coverage discipline around existing behavior.

## Impact

- Affected code: `crates/lorcana-cards/tests`, potentially small test-support additions in `crates/lorcana-core` only if existing public query/view APIs cannot express required assertions.
- No production gameplay behavior, card schema, public rules semantics, or external dependency changes are intended.
- Existing behavior tests should remain valid while representative tests are migrated incrementally.
- The harness must remain deterministic and headless, must not parse card text, and must fail loudly rather than hiding unsupported mechanics.
