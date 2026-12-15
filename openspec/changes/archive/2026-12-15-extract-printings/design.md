# Design

## Context

`CardFile` is `{ schema_version, definition, printings }` (`schema.rs:607`). Membership per set is already derived from printings. The registry builds from card files and set manifests.

## Goals / Non-Goals

**Goals:**
- Gameplay files change only when mechanics change.
- A new set adds one printings file and optional new definitions.

**Non-Goals:**
- Changing definition identity, deck-copy rules or errata revision files.
- Adding fields to printings (images, prices).

## Decisions

1. **One printings file per set**, sorted by collector number, each entry `PrintingEntry(definition: "id", collector_number, rarity, language)`; the set number comes from the file's set manifest, removing the per-printing `set` field. Alternative: one global printings file; rejected, it grows without bound and conflicts on every set.
2. **A definition with no printing is a validation error**, and a printing referencing no definition is a dangling-reference error. Both are reported with stable diagnostics.
3. **Registry exposes the same derived views** (per-set membership, printing lookup), so engine and test code is unaffected.
4. **Share the version 2 migration** with `simplify-card-expression-schema`; the migrator writes both layouts and gates on registry equality of definitions plus printings.

## Risks / Trade-offs

- Two files per card now need joining for `show`. Mitigated by the CLI join.
- Ordering between this change and the schema change can cause rework; keep the order documented in both proposals.
