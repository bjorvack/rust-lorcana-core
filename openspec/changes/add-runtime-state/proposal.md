# Proposal

## Why

The rules engine needs a deterministic, typed state foundation before effects, payments, turn actions, and triggers can be implemented correctly. `docs/engine-model.md` defines the object lifetimes, zones, stacks, modifiers, event provenance, and replay guarantees that prevent common rules errors such as stale references, accidental stack movement, or transient lethal damage becoming visible.

## What Changes

- Add a `runtime-state` capability covering typed identifiers and object lifetimes, ordered players, zones and visibility, card stacks, modifiers, event records, deterministic command execution, and replay support.
- Distinguish a card in the Play zone from a card that is actually considered in play.
- Represent Shift-style stacks as ordered runtime objects whose top card supplies current characteristics and whose stack movement is atomic by default.
- Preserve printed characteristics and apply modifiers through explicit active modifiers with resolved, continuous, or historical amount semantics.
- Record every game occurrence with enough provenance to support historical expressions and rule distinctions such as discarded versus moved to discard.
- Provide seeded RNG, deterministic snapshots, public/private views, and replay from choices and events without exposing hidden information.

## Capabilities

### New Capabilities

- `runtime-state`: Deterministic state, identity, zones, stacks, modifiers, event provenance, and replay primitives for the rules engine.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Primarily affects `crates/lorcana-core`; `crates/lorcana-cards` supplies definitions through the card catalog.
- Establishes state and event primitives consumed by effect resolution, payments, turn actions, keywords, and card behavior tests.
- Does not implement the resolution machine, bag, game-state-check fixpoints, turn actions, or Set 1 card behavior.
- Does not implement locations, multiplayer gameplay, networking, UI, or AI.
