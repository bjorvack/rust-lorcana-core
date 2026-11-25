# Proposal

## Why

Expression semantics define what cards mean, but the engine also needs an explicit resolution machine. Without it, nested plays, trigger timing, duration expiry, game-state checks, and replacements are likely to be implemented as recursion or post-event fixes, producing rules errors. `docs/engine-model.md` and `docs/rules-map.md` identify these as high-risk official semantics.

## What Changes

- Add an `effect-resolution` capability covering explicit resolution continuations, player choices, nested play barriers, game-state-check fixpoints, bag ordering, trigger lifecycle, duration expiry, and replacement application.
- Queue triggers without resolving them and resolve pending triggers only at official barriers.
- Implement game-state checks as checkpointed fixpoints that complete all results before pending triggered abilities resolve.
- Implement the bag as a per-player, unordered resolution process governed by active-player order.
- Keep nested action effects after their parent effect but before older bag triggers.
- Apply typed durations and replacement effects at official checkpoints, with replacements rewriting proposed events before they occur.
- Validate every player-facing choice and treat unavailable mandatory choices as resolvable-without-effect rather than illegal actions.

## Capabilities

### New Capabilities

- `effect-resolution`: The deterministic resolution machine for effects, choices, triggers, game-state checks, the bag, durations, and replacements.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-core` and depends on runtime state, expression semantics, and payments.
- Provides the execution engine used by turn actions, keywords, and full card content.
- Does not define expression vocabulary; it consumes the contract established by `prove-expression-semantics`.
- Does not implement turn-action announcement processes, locations, multiplayer rules, or later-set mechanics.
