# Design

## Context

Batch 10 parked the last two cards on missing primitives. This change follows the round-1–4 pattern: typed vocabulary over recorded/proposed event provenance, loud failures on unsupported use, and validation in `lorcana-cards` so malformed data fails at load.

## Goals / Non-Goals

- Goals: Raya's defender-gated damage rewrite and Sleepy's own-play exerted entry become expressible with typed, data-driven primitives; no card-ID branching anywhere.
- Non-Goals: floating-observer challenge wordings ("whenever a character challenges …" with the source outside the challenge) — the predicate pins the replacement's own source into a role, which is the only printed shape the campaign needs; conditional or time-limited entry markers; player choice among several applicable replacements (still the round-3 tracked limitation).

## Decisions

### D1. The challenge context rides the proposed facts, not ambient state

`ProposedEventFacts.challenge: Option<ProposedEventChallenge { challenger, defender }>` is filled only by the challenge-damage seam (`propose_challenge_damage`). A predicate keyed on the facts is therefore precise: an effect that deals damage *during* a challenge (a declaration trigger, say) proposes facts with no challenge context, so a challenge-gated rewrite can never steal it — reading the ambient `state.challenge` (as `Predicate::InChallenge` does for static conditions) would over-apply to exactly those events. Effect-clause proposals (`proposed_event_facts` in the resolver) carry `challenge: None`.

### D2. The predicate pins the source into a role and queries the other role

`Predicate::ProposedEventChallenge { role, other }`: the evaluation scope's source must hold `role` in the proposed challenge (mirroring `InChallenge`'s source-pinning — a floating replacement with no source can never establish "this character"), and the opposite role's object must match `other`. The `other` query evaluates like a proposed victim: a non-play zone is vacuity (false), the owner scope resolves against the replacement's controller ("yours"/"opposing"), then the full card query runs on the object's top card. Outside a proposed-event scope, or for proposals without a challenge context, the predicate does not hold — the same vacuity `ProposedEvent` uses, with validation steering encoders to replacement `applies_to`.

### D3. Raya's exactness comes from composing the role gate with a victim query

A challenge proposes **two** damage events: the challenger's deal (victim = defender) and the defender's deal (victim = challenger); both facts carry the same challenge context. The role gate alone would match both, so the rewrite's `applies_to` must compose `ProposedEvent { kind: DamageDealt, victim: <your-characters query> }` with the challenge predicate: the defender is always an opposing character, so the owner-scoped victim query excludes the wrong event, and the role gate excludes every challenge the source does not participate in as challenger. Because the incoming damage's victim *is* the source for the matching event, the composition is exact. `card-schema.md` documents the paired-events caveat: a challenge-gated rewrite without a scoped victim query (`victim: None`) would rewrite the defender's incoming damage instead.

"she takes no damage" needs no healing-shaped clause: when a replacement applies, the challenge pass never places that damage and the rewrite clause runs in its place — an empty `Sequence([])` rewrite is the honest encoding of a prevented event.

### D4. The entry marker is a shape-checked static, consumed by the play paths

`StaticModifier::EntersPlayExerted` is an *entry state*, not a continuous modifier: the continuous static scan (`apply_static_modifiers`) already skips every non-`Characteristic` modifier, so the marker needs no arm there and reads as nothing while the card is in play. Both play paths read the printed marker from the played card's definition — `commit_play` (hand plays and Shift entries; applied after Shift inheritance so a Shift onto a ready stack still enters exerted, exactly where Bodyguard's optional entry is applied) and the resolver's `play_one_card_for_effect` (effect-initiated plays, so a deck-top play of the card honors its printed text too). Both apply before the `PlayedCard` event makes the entry observable, mirroring Bodyguard (CR 8.3.2's enter-play state, not a separate exert action — no `ObjectExerted` event fires). Drying and the ready step are untouched: the character enters exerted and readies on the next ready step.

A `CardDefinition::enters_play_exerted()` helper honors only the canonical shape (unconditional, `IndefiniteWhileSourceInPlay`); validation rejects every other form so a conditional or time-limited marker can never silently apply as unconditional. Engine-side, the helper's shape gate is the fail-loudly fallback for states built without validation.

### D5. Validation rounds out both variants

- `ProposedEventChallenge` outside a replacement's `applies_to` reuses `proposed-event-outside-replacement` (the same walk that guards `ProposedEvent`); the `other` query goes through the standard query read.
- `EntersPlayExerted` on a non-character reuses `character-only-operation` (an exerted entry is a character state, like every keyword grant). A conditional or finite-duration marker gets the new `invalid-entry-marker` diagnostic.

## Risks / Trade-offs

- `ProposedEventFacts` and `Predicate` gained members: the two runtime construction sites and the one validation walk were updated; serde defaults keep existing card files and generated replacement facts unchanged (`challenge: None`, new predicate only in authored files).
- The effect-play path now honors the printed marker, a behavior change for any effect-initiated play of a marker card — none exist today, and it matches the printed text's unconditional wording.
- The paired-challenge-damage caveat is a documentation guard, not a static rejection: `victim: None` remains a legitimate proposed-event form for other shapes, and validation cannot see which side a rewrite means.
