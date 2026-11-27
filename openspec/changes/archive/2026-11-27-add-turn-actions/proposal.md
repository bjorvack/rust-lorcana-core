# Proposal

## Why

Core gameplay is driven by explicit turn actions with official internal ordering. Playing a card, questing, challenging, using an activated ability, inking, and ending a turn each have checkpoints where costs, triggers, damage, and game-state checks must be sequenced correctly. `docs/engine-model.md` defines these processes and their bag checkpoints.

## What Changes

- Add a `turn-actions` capability for setup, turn phases, inking, playing cards, activated abilities, questing, challenging, and the enter-play pipeline.
- Make every core action an explicit process: validate legality, choose costs, calculate totals, pay, execute configured effects, queue triggers, run game-state checks, and resolve the bag at the correct barriers.
- Preserve official quest and challenge state machines, including lore before quest triggers, declaration triggers before challenge damage, simultaneous damage, and after-challenge effects.
- Apply enter-play modifiers during the play process with no unmodified intermediate in-play state.
- Keep actions unsupported when their runtime is out of scope, including character movement and location behavior in the first milestone.

## Capabilities

### New Capabilities

- `turn-actions`: Deterministic setup, turn structure, core player actions, action-local checkpoints, and enter-play application.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Affects `crates/lorcana-core` and the command surface exposed to tests or future clients.
- Depends on card catalog, runtime state, expression semantics, payments, and effect resolution.
- Does not implement keywords themselves; keyword behavior is specified by `add-set-one-keywords`.
- Does not implement locations, moving characters to locations, multiplayer, UI, networking, or AI.
