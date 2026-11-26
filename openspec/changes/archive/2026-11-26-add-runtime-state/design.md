# Design

## Context

The core crate is empty except for its version constant. `docs/engine-model.md` defines the state model, and the expression capability will rely on this state for references, values, event queries, and duration expiry. This change should therefore establish primitives before the resolution machine is built.

## Goals / Non-Goals

**Goals:**

- Make identity, zone, stack, modifier, and event behavior explicit and testable.
- Keep the state deterministic and replayable from the first implementation.
- Preserve future compatibility for multiplayer, generalized stacks, counters, and later-set modifiers.

**Non-Goals:**

- Implement trigger queueing, the bag, game-state-check checkpoints, or replacement application.
- Implement turn actions such as ink, play, quest, challenge, or activated abilities.
- Implement locations, multiplayer rules, UI views as a product, or networking.
- Encode Set 1 card content.

## Decisions

### Explicit identity hierarchy

Use distinct IDs for definition, physical card, in-play object lifetime, ability instance, generated effect instance, and event. A card leaving play resets its in-play object lifetime while preserving physical identity.

*Alternative:* one ID reused across zones. Rejected because it cannot express “same card” versus “new object” distinctions required by zone-change rules.

### Zones, visibility, and in-play status are separate

Zone membership, visibility, and in-play status are separate facts. A card can be in the Play zone while facedown or underneath a stack and still not count as in play.

*Alternative:* derive in-play status solely from zone. Rejected because Shift stacks and facedown cards make that assumption false.

### Stacks are first-class state

A stack stores ordered entries plus shared state and modifiers. Normal movement is an atomic zone-transition batch. Explicit extraction is a separate operation introduced only when a card requires it.

*Alternative:* model Shift as a list of independent cards. Rejected because shared damage, ready state, drying state, and atomic movement would be easy to get wrong.

### Modifiers are records, not field writes

Characteristics are derived from printed values plus active modifier records. Each modifier records target, characteristic, operation, source, duration, application mode, and amount timing.

*Alternative:* write adjusted values onto the card. Rejected because it loses printed values, source causation, duration, and continuous recalculation.

### Events are the historical source of truth

Every committed occurrence becomes a provenance-bearing record. Historical expressions and future regression assertions read from this log rather than reconstructing causes after the fact.

*Alternative:* derive history from ad hoc state inspection. Rejected because it cannot distinguish discarded from moved, paid from removed, or banished in challenge from banished by ability.

### Determinism is a state-level contract

All randomness comes from an injected seeded source. Command validation occurs before state mutation, committed transitions are atomic, and snapshots plus choices allow replay. Public/private views are generated from state without leaking hidden information.

*Alternative:* allow ad hoc `rand::thread_rng` and best-effort rollback. Rejected because replay tests and UI privacy would become unreliable.

## Risks / Trade-offs

- [Large state type becomes a god object] → Keep state primitives cohesive but expose focused modules and views; resolution logic belongs to `add-effect-resolution`.
- [Event records grow large] → Keep records typed and lean, storing references rather than duplicating full card definitions.
- [Atomic stack batches complicate tests] → Add focused unit tests for stack move, extraction, and simultaneous leave-play batches.
- [Modifier ordering can be ambiguous] → Record application order and source; define ordering explicitly when a golden case requires it rather than inventing behavior.
