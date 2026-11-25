# Proposal

## Why

The First Chapter milestone requires nine keywords: Bodyguard, Challenger, Evasive, Reckless, Rush, Shift, Singer, Support, and Ward. They interact with play permissions, challenge legality, damage, readying, singing, target eligibility, and duration expiry, so they should be specified as one durable keyword capability rather than scattered card logic.

## What Changes

- Add a `set-one-keywords` capability for all nine First Chapter keywords as typed instances with parameters, durations, and rule-modifier hooks.
- Implement keyword effects through the existing expression, payment, turn-action, and resolution models rather than card-specific branches.
- Cover generalized Shift behavior needed by Set 1 without assuming every later Shift variant is an ink cost.
- Cover singing as an alternate play cost using an eligible character and the singer’s effective singing cost.
- Cover Support’s resolved-once amount, current target eligibility, and duration.
- Require interaction tests for keyword stacking, duration expiry, challenge legality, and keyword-driven permissions.

## Capabilities

### New Capabilities

- `set-one-keywords`: Typed First Chapter keyword behavior, grants, durations, and rule-modifier hooks.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-core`, keyword validation in `crates/lorcana-cards`, and Set 1 card content.
- Depends on runtime state, effect resolution, turn actions, and payments.
- Does not implement later-set keywords, Sing Together, Boost, locations, multi-ink cards, or ink-drop counters.
- Does not encode Set 1 cards; `add-set-one-content` owns the catalog.
