# Proposal

## Why

Each card file embeds its printings (set, collector number, rarity, language). 216 printings across 204 definitions mean every reprint or new set edits the gameplay file, mixing mechanics review with catalog bookkeeping. Set 2 will reprint cards, which makes this the cheapest point to separate them.

## What Changes

- Move printings out of `cards/*.ron` into per-set printing files, e.g. `cards/sets/set-1-printings.ron`, each entry referencing a definition ID.
- Keep set membership derived from printings, and keep the unknown-set and unknown-definition checks.
- Update the loader, registry and CLI `show` to join definitions and printings.
- Keep Enchanted printings as printings of the existing definition.

## Capabilities

### New Capabilities

### Modified Capabilities
- `card-catalog`: file organization changes so a gameplay definition file no longer carries printings.

## Impact

- `crates/lorcana-core/src/schema.rs` (`CardFile`), `crates/lorcana-cards/src/{loader,registry,validation}.rs`, `crates/lorcana-cli`.
- All `cards/*.ron`; new `cards/sets/set-N-printings.ron`; `scripts/generate-set-one-catalog.py`.
- `docs/card-schema.md`, `docs/set-01-scope.md`.
- Should land after `simplify-card-expression-schema` so there is one schema migration rather than two; the printings split can share the version 2 bump.
