# Proposal

## Why

Cards must be authored as versioned, strongly typed RON data rather than card-specific Rust branches. The project needs a validated card registry before the runtime can interpret effects, and `docs/card-schema.md` defines the identity, kind, validation, evolution, and printing boundaries that make that possible.

## What Changes

- Add a `card-catalog` capability covering versioned card definitions, stable identity, name collections, ink collections, kind-specific statistics, keywords, abilities, effects, and validation.
- Load RON card files and set manifests into a deterministic registry with stable lookup, per-set views, and collected diagnostics.
- Separate gameplay definitions from physical printings in the authoring format itself: each card file holds one definition and its printings; reprints add printing entries, and only mechanical errata creates a new definition.
- Declare sets in manifest files and derive per-set membership from printings, rejecting printings that reference an unknown set.
- Identify definitions by full-name slug in a flat `cards/` layout, with the filename required to equal the definition ID.
- Reject unknown fields, invalid kind/statistic combinations, duplicate identities, invalid references, malformed classifications or inks, and unsupported card kinds with clear machine-readable errors.
- Keep printed card text as display and audit data only; behavior must come from typed definitions.
- Establish additive schema evolution: version every file, prefer additive fields, require migration for semantic changes, and fail on unknown future variants.

## Capabilities

### New Capabilities

- `card-catalog`: Loading, validation, identity, registry organization, schema evolution, and printing boundaries for typed card definitions.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-core`, which owns the schema and AST types as pure serde-native data, and `crates/lorcana-cards`, which gains the `cards → core` dependency and owns RON loading, validation, registry construction, and diagnostics.
- Affects the `cards/` RON corpus layout (flat definitions, `cards/sets/` manifests) and validation commands exposed through `lorcana-cli`.
- Provides the validated registry consumed by `crates/lorcana-core`.
- Does not implement effect execution, deck construction policy, locations, multiplayer, or later-set mechanics.
- Requires catalog regression tests for structural and semantic validation failures.
