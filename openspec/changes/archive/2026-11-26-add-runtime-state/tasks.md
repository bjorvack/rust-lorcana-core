# Tasks

## 1. Identity and players

- [x] 1.1 Implement distinct definition, card-instance, in-play object, ability-instance, effect-instance, and event identifiers, and verify a returning card receives a fresh in-play lifetime while retaining physical identity.
- [x] 1.2 Implement ordered players with an active-player cursor and player selectors, and verify turn order and selector resolution do not assume exactly two players.
- [x] 1.3 Add unit tests for ability and generated-effect lifetime separation, including a generated effect that outlives its source.

## 2. Zones, visibility, and stacks

- [x] 2.1 Implement zones, visibility states, public/private classification, and inkwell face protection, and verify no query exposes an inked card’s face.
- [x] 2.2 Implement the distinction between Play-zone membership and in-play status, and verify facedown cards and cards underneath a stack are excluded from in-play queries.
- [x] 2.3 Implement stacks with ordered entries, top-card characteristics, shared ready/exerted/drying/damage state, and modifiers, and verify Shift-style state inheritance.
- [x] 2.4 Implement atomic stack movement as a zone-transition batch and verify whole-stack movement, explicit extraction as a separate operation, and no partial default moves.

## 3. Characteristics and modifiers

- [x] 3.1 Implement derived characteristics from printed values plus active modifiers without mutating printed values, and verify raw signed values are preserved.
- [x] 3.2 Implement resolved-once, continuous, and historical modifier amount timing, and verify a support-like resolved amount does not reread current source strength.
- [x] 3.3 Implement duration-aware modifier expiry and verify expired modifiers stop contributing to effective values.

## 4. Events and determinism

- [x] 4.1 Implement provenance-bearing event records with kind, source, cause, controller, affected objects, transitions, references, and ordering, and verify banish and discard causes are distinguishable.
- [x] 4.2 Implement command validation and atomic commit so illegal commands leave state and committed events unchanged.
- [x] 4.3 Implement seeded random behavior, deterministic snapshots, event-log replay, and public/private views, and verify same-seed replay matches state without leaking private information.
- [x] 4.4 Add invariant tests for single-zone membership, unique object lifetimes, modifier duration, stack in-play status, and rollback behavior.

## 5. Documentation and quality gate

- [x] 5.1 Update `docs/engine-model.md` only if implementation decisions refine the documented model, and verify the documented behavior and tests remain aligned.
- [x] 5.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after the state primitives are reviewed and implemented.
- Begin resolution, payment, and turn-action work against this stable state substrate.
