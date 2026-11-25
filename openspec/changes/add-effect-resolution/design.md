# Design

## Context

The state capability provides game state and events; the expression capability defines meaning; the payment capability supplies cost outcomes. This change adds the execution ordering that ties them together. `docs/engine-model.md` specifies continuations, checkpoints, the bag, turn structure, and replacement behavior.

## Goals / Non-Goals

**Goals:**

- Make official ordering explicit rather than relying on call order.
- Preserve causation during simultaneous changes and partial replacements.
- Keep resolution deterministic, replayable, and card-agnostic.
- Prepare a clean seam for turn actions and keyword hooks.

**Non-Goals:**

- Define expression syntax or timing categories; consume the expression contract.
- Implement turn-action processes or their command entry points.
- Add later-set mechanics, locations, or multiplayer gameplay.
- Provide a UI or AI strategy layer.

## Decisions

### Continuation machine, not recursive interpretation

Represent effect, nested-action, payment, choice, bag-barrier, game-state, and duration work as explicit resolution steps. A step either completes, yields a choice or payment, schedules continuations, or reports failure.

*Alternative:* recursively interpret AST nodes. Rejected because nested play, bag barriers, and checkpoints would become implicit call-stack behavior and hard to replay.

### Checkpointed game-state checks

At each official checkpoint, find conditions, apply all results, queue resulting triggers, and repeat until stable. This prevents transient lethal damage from banishing early and preserves simultaneous causation.

*Alternative:* run checks after every mutation. Rejected because internal intermediate states would become visible and trigger timing would be wrong.

### Bag is per-player and unordered

Each player has a pending set. The active player chooses among their own abilities and fully resolves each one. When they have none, the bag passes in turn order. New triggers join later checks.

*Alternative:* use a global stack ordered by trigger creation. Rejected because it contradicts official bag behavior.

### Nested actions use explicit barriers

A nested play waits for its parent effect to finish, then resolves before older pending triggers. A bag barrier marks that boundary.

*Alternative:* allow nested play to interrupt its parent. Rejected because it violates documented resolution timing.

### Replacements are pre-event rewrites

Replacements form a pipeline over proposed events. Self-replacement applies first, the affected player chooses among applicable replacements, each applies once, duplicates do not stack, and partial replacement rewrites only one node.

*Alternative:* apply the event then undo or adjust it. Rejected because history, triggers, and last-known information would be based on an event that officially did not occur.

### Failure is typed, not silent

No legal target, unpayable cost, declined option, and unsupported effect are distinct outcomes. Unsupported capabilities raise stable errors; legitimate empty results resolve as defined by the rules.

*Alternative:* return success for all no-op paths. Rejected because schema drift and missing primitives would look like valid behavior.

## Risks / Trade-offs

- [Continuation state is complex to debug] → Include deterministic step traces and replayable snapshots in tests.
- [Fixpoint checks could loop] → Bound repeated work through stable-state detection and add termination property tests before claiming the Set 1 kernel.
- [Replacement ordering may be underspecified] → Follow current rules, record decisions in the design docs, and use golden cases for partial replacement.
- [Overlap with expression spec] → Expression defines what a construct means; this capability defines when and in what order it executes.
