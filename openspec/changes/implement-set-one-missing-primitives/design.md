# Design

## Context

The engine already has typed expressions, explicit resolution continuations, payment planning, generated payment modifiers for static configuration, zone visibility, modifiers, trigger contexts, nested actions, and duration checkpoints. Set 1 authoring exposed gaps where the model or runtime lacks a general primitive. The card catalog itself is not the primary deliverable here; this change supplies the missing machinery that later card batches consume.

Relevant constraints remain: cards are data, runtime behavior must not branch on card IDs, unsupported configured behavior must fail loudly, and all timing follows Comprehensive Rules 2.3.0. Every bug or semantic correction starts with a regression test.

## Goals / Non-Goals

**Goals:**

- Add the missing primitive families in small, independently testable batches.
- Keep expression additions typed, additive, serde-versioned by the existing schema validation, and visible in the primitive inventory.
- Route effect-initiated plays through existing turn-action, payment, stack, trigger, and bag machinery rather than implementing a parallel play path.
- Give generated ongoing operations stable identity, provenance, and duration independent of card object lifetimes where required.
- Provide enough tests for each primitive family that Set 1 card encoding can consume it safely.

**Non-Goals:**

- Completing every remaining Set 1 card or marking catalog cards `Encoded` in this change.
- Implementing later-set-only mechanics unless they are the same primitive needed by Set 1.
- Runtime parsing of card text or wording-driven behavior in the engine.
- UI, networking, or AI decision logic.

## Decisions

### Implement primitive families, not card-shaped patches

Work proceeds by primitive family: trigger predicates, static modifiers, generated operations, cost-bounded queries, effect plays, zone movement/reveal, then conditional banishment or replacements. Each family starts with a failing focused regression test using synthetic cards or minimal Set 1 fixtures. A card-specific implementation or a partial no-op is not acceptable.

Alternative considered: encode the remaining cards one at a time and add whatever branch each needs. Rejected because it violates the shared-primitive invariant and would distribute timing and provenance bugs across card-specific code.

### Extend expressions additively and validate loudly

New trigger predicates, query constraints, references, durations, and effect operations are added as typed variants or explicit fields with backward-compatible defaults where possible. Semantic validation rejects malformed references, impossible target scopes, duplicate source costs, and unsupported combinations. Runtime execution returns the existing typed unsupported/error path rather than silently skipping a clause.

Alternative considered: reuse loose strings or generic key/value payloads. Rejected because it undermines typed validation, replay stability, primitive inventory generation, and the no-runtime-text-parsing rule.

### Centralize generated ongoing operations in state

Payment modifiers, continuous modifiers, floating triggers, delayed triggers, and similar generated operations need a common state representation or coordinated sibling representations with stable generated-effect identity, source provenance, controller, target scope, creation event, duration, and consumption state. Expiry is evaluated at existing duration checkpoints before game-state checks.

Alternative considered: store only the data needed by each current card. Rejected because Steal from the Rich, Lantern-style reductions, object-linked durations, and delayed triggers share the same lifetime/provenance problem; separate minimal stores would diverge.

### Reuse the normal play pipeline for effect-initiated plays

Effects that allow or instruct a player to play a card construct a typed nested play action with restrictions (card selection, cost mode, permissions, and expiry). They enter the existing nested-action/barrier path and quote/plan through the payment algebra. Free play is represented as a play option/payment mode, not by rewriting the printed cost. Declining or having no legal candidate produces no partial payment or zone transition.

Alternative considered: directly move the selected card into play and manually fire events. Rejected because it would bypass cost legality, trigger ordering, stack state, replacement/replay behavior, and payment provenance.

### Make static abilities continuous and source-aware

Static abilities evaluate from current state whenever characteristics, legality, or permissions are queried. Source-aware targeting uses a typed source/self target, distinct from a name query, so duplicate copies do not affect each other. Dynamic amounts are recalculated rather than snapshotted unless the expression explicitly uses a resolved-once value.

Alternative considered: instantiate static modifiers once when the source enters play. Rejected because hand-size, item-count, classification-count, and conditional modifiers must respond continuously to state changes.

### Represent zone state and visibility explicitly

Movement effects carry destination placement plus explicit visibility and readiness/exertion when the destination supports those states. Reveal remains a separate operation/provenance concept even when it is bundled into movement, because looking at a hidden card, revealing it publicly, and changing zones have different visibility outcomes.

Alternative considered: infer visibility and exertion from destination zone alone. Rejected because inkwell cards can be facedown and either ready or exerted, and reveal is event-scoped rather than identical to zone publicity.

## Risks / Trade-offs

- Trigger predicate breadth can overfit Set 1 wording → model event predicates from rules concepts (event kind, actor, object, cause, zone transition, classification) rather than sentence shapes.
- Generated-operation lifetimes interact with replacements, the bag, and turn boundaries → implement expiry at one shared checkpoint and add replay/invariant tests around turn transitions.
- Effect-initiated plays can recursively produce further effects or triggers → use the existing explicit continuation and step-limit machinery; never recurse through host-language calls.
- Static continuous evaluation can become expensive or circular → cache only where invalidation is exact, prohibit dependency cycles loudly, and keep evaluation deterministic.
- Reveal and private inspection can leak hidden information through snapshots or logs → extend view filtering and event provenance together, with visibility regression tests.
- The primitive surface may grow faster than Set 1 needs → implement only families tied to pending Set 1 cards, in dependency order.

## Migration Plan

1. Land each primitive family behind typed schema validation and regression tests.
2. Update the primitive inventory and relevant design docs in the same batch.
3. Regenerate card drafts only after a primitive family is complete; apply new encodings in the existing Set 1 content workflow rather than this primitive change.
4. Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh` before completion.

Rollback is ordinary git reversion of the primitive batch; no persistent external data migration exists.
