# Design

## Context

The resolution machine already handles effects, choices, checkpoints, the bag, durations, and replacements. The payment planner handles cost selection and atomic application. This capability defines when those pieces are invoked for setup, turn phases, and player actions.

## Goals / Non-Goals

**Goals:**

- Make each action’s internal ordering explicit and testable.
- Reuse one payment and resolution model across all actions.
- Preserve deterministic command validation and rollback.
- Leave clean extension points for locations, movement, and later keyword hooks.

**Non-Goals:**

- Implement keyword effects; only generic action hooks are needed here.
- Add card-specific behavior or command validation based on card IDs.
- Implement location movement or multiplayer turn order rules.
- Build UI, networking, or AI.

## Decisions

### Actions are explicit state machines

Ink, play, activated ability, quest, challenge, and future movement are modeled as processes with named stages and barriers. This makes official timing visible and testable.

*Alternative:* implement actions as single functions that mutate state. Rejected because internal bag and checkpoint boundaries would be hidden and difficult to assert.

### Play options delegate to payments

A play action announces the card, asks the payment model for legal complete options, calculates the quote, and applies the selected plan atomically. Enter-play application follows successful payment.

*Alternative:* let each action manage ink and exertion directly. Rejected because alternate costs, reductions, rollback, and cost-produced context would diverge.

### Actions remain in the Play zone during resolution

An action card stays in the Play zone while resolving and does not include itself in discard checks made during that resolution. Its normal zone transition happens after resolution according to the rules.

*Alternative:* move the action to discard immediately. Rejected because it would create false historical information during its own resolution.

### Challenge phases are separate

Declaration and damage are distinct steps with their own bag and game-state barriers. Damage is simultaneous. Removing a participant before damage prevents that damage, while readying a challenger does not remove it.

*Alternative:* calculate all challenge effects at declaration. Rejected because declaration triggers, removal, and replacement effects would not be able to change the outcome.

### Enter-play is part of play, not a trigger

Enter-play modifiers are applied during the play process before the card becomes an observable unmodified in-play object. On-play triggers remain normal triggers resolved afterward.

*Alternative:* represent all enter-play behavior as triggers. Rejected because the official pipeline has no intermediate state and is not replacement behavior.

### Unsupported actions fail loudly

Movement and location behavior have explicit extension points but are rejected until implemented. This keeps incomplete actions from becoming accidental no-ops.

*Alternative:* allow movement by reusing quest or play code. Rejected because it would encode later mechanics incorrectly before their architecture is reached.

## Risks / Trade-offs

- [Action state machines become verbose] → Share common validation, payment, checkpoint, and bag helpers while keeping action-specific stages explicit.
- [Challenge timing has many edge cases] → Use the documented challenge scenarios and keyword interaction tests before encoding Set 1 content.
- [Enter-play versus trigger distinction may be subtle] → Cover both with representative fixtures and event-trace assertions.
- [Rollback touches multiple subsystems] → Rely on payment and state transaction boundaries and test rollback after each partial stage.
