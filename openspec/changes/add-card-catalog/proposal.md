# Proposal

## Why

Cards must be authored as versioned, strongly typed RON data rather than card-specific Rust branches. The project needs a validated card registry before the runtime can interpret effects, and `docs/card-schema.md` defines the identity, kind, validation, evolution, and printing boundaries that make that possible.

## What Changes

- Add a `card-catalog` capability covering versioned card definitions, stable identity, name collections, ink collections, kind-specific statistics, keywords, abilities, effects, and validation.
- Load RON card definitions into a deterministic registry with stable lookup and diagnostics.
- Reject unknown fields, invalid kind/statistic combinations, duplicate identities, invalid references, malformed classifications or inks, and unsupported card kinds with clear machine-readable errors.
- Keep printed card text as display and audit data only; behavior must come from typed definitions.
- Separate gameplay definitions from physical printings and use full name—not definition identity—for deck-copy limits.
- Establish additive schema evolution: version every file, prefer additive fields, require migration for semantic changes, and fail on unknown future variants.

## Capabilities

### New Capabilities

- `card-catalog`: Loading, validation, identity, registry organization, schema evolution, and printing boundaries for typed card definitions.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-cards`, the `cards/` RON corpus, and validation commands exposed through `lorcana-cli`.
- Provides the validated registry consumed by `crates/lorcana-core`.
- Does not implement effect execution, deck construction policy, locations, multiplayer, or later-set mechanics.
- Requires catalog regression tests for structural and semantic validation failures.
