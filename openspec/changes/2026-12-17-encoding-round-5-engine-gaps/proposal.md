# Proposal

## Why

Batch 10 of the Set 2 encoding campaign parked 2 cards on the last known missing engine primitives. This is planned as the FINAL engine round of the campaign; the next batch encodes everything that remains:

1. **Challenge-defender gate on replacements** — Raya – Leader of Heart ("Whenever this character challenges a damaged character, she takes no damage from the challenge.") needs a replacement `applies_to` that reads the proposed challenge's defender and its state. `ProposedEventFacts` carries only kind/victims/amount, so "challenges a damaged character" cannot gate a replacement without widening it to every challenge.
2. **Enter-play-exerted for a card's own play** — Sleepy – Nodding Off ("This character enters play exerted.") has no way to mark its own normal play: `enter_exerted` exists only on effect-initiated `PlayCards` (deck-top plays) and Bodyguard's exerted entry is keyword-internal to the turn machine's play declaration.

## What Changes

- `ProposedEventFacts` gains `challenge: Option<ProposedEventChallenge>` (the challenger and defender object instances). Only the challenge-damage seam fills it; effect-initiated damage proposals carry none, so a challenge-gated condition never rewrites effect damage that merely happens during a challenge.
- `Predicate::ProposedEventChallenge { role, other }` is a replacement-`applies_to` predicate: the source must hold `role` in the proposed event's challenge context and the opposite role's object must match the `other` card query (evaluated like a proposed victim: play zone, owner scope from the replacement's controller, full card match). Composed with `Predicate::ProposedEvent { kind, victim }` it encodes "this character challenges a damaged character, [rewrite its incoming damage]".
- `StaticModifier::EntersPlayExerted` marks a character to enter play exerted. Both play paths (the turn machine's `commit_play` for hand plays and Shift entries, and the resolver's effect plays) honor the marker as the same enter-play state Bodyguard's optional entry uses, after Shift inheritance and before the played-card event makes the entry observable. Drying and the ready step are untouched: the character enters exerted and readies normally.
- Validation: the new predicate is legal only in a replacement's `applies_to` (mirroring `ProposedEvent`); the marker must be an unconditional, while-source-in-play static on a character (new `invalid-entry-marker` diagnostic; non-character carriers reuse `character-only-operation`).
- Docs: `expression-semantics.md` covers the new predicate and the marker; `card-schema.md` documents both encodings and the paired-challenge-damage caveat; `engine-model.md` records the challenge context on proposed facts and the entry-marker step in the enter-play pipeline.

Constraint honored: `crates/lorcana-cli` constructs the touched enums additively and keeps compiling untouched.

## Capabilities

### Modified Capabilities

- `expression-language`: the challenge-defender proposed-event predicate and the enters-play-exerted static marker.
- `runtime-state`: the challenge context carried by challenge-damage proposals, and the play paths honoring the printed entry marker.

## Impact

- `crates/lorcana-core`: `expression/{values,ability}.rs`, `state/eval/{mod,query}.rs`, `state/mod.rs`, `schema.rs`, `resolution/machine/{replacements,effects}.rs`, `turn/machine/actions.rs`, plus tests.
- `crates/lorcana-cards/src`: `semantic.rs` validation and `diagnostics.rs` (new `invalid-entry-marker` code).
- Docs: `expression-semantics.md`, `card-schema.md`, `engine-model.md`.
- Untouched: `cards/**`, `crates/lorcana-cards/tests/**`, `crates/lorcana-cli/**`.
