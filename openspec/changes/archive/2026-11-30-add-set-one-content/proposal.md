# Proposal

## Why

The engine is not complete until The First Chapter is represented as data and proven by behavior coverage. `docs/set-01-scope.md` defines 204 base gameplay cards, twelve Enchanted printings, keyword interaction requirements, and completion criteria that guard against untested or incorrectly interpreted card text.

## What Changes

- Add a `set-one-catalog` capability covering the complete Set 1 gameplay catalog, printing links, official-text verification, behavior coverage, and catalog hardening.
- Author all 204 base gameplay cards in the validated RON schema using shared primitives only.
- Link the twelve Enchanted alternate-art printings to their existing gameplay definitions without new gameplay logic.
- Record official wording interpretations where Set 1 wording and later reprint wording differ.
- Provide behavior tests for every non-vanilla card and interaction tests for every keyword.
- Add replay, invariant, and validation hardening, and maintain a card-coverage matrix with rule references and test locations.

## Capabilities

### New Capabilities

- `set-one-catalog`: Complete, validated, and behavior-tested First Chapter card content and printing linkage.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects the `cards/` RON corpus, `crates/lorcana-cards`, and `crates/lorcana-core` regression tests.
- Requires all prior capabilities: expression proof, catalog, runtime state, payments, resolution, turn actions, and Set 1 keywords.
- May propose new general primitives if a card cannot be expressed; it must not add card-ID branches.
- Does not implement locations, multiplayer, later-set mechanics, UI, networking, or AI.
