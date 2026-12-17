# Design

## Context

Round-3 encoding batches parked ~15 cards on 11 engine gaps. This change follows the round-1/round-2 pattern: typed vocabulary variants over recorded event provenance, loud failures on unsupported use, and validation in `lorcana-cards` so malformed data fails at load instead of resolving wrong.

## Goals / Non-Goals

- Goals: every parked card's printed shape becomes expressible with typed primitives; no card-ID branching; serde compatibility for existing card files.
- Non-Goals: granter-anchored indefinite grants ("while the granter is in play" beyond the existing source-anchored duration); location movement; random choices.

## Decisions

### D1. Leaves-play trigger mirrors the damage-trigger pattern
`TriggerExpr::CardLeftPlay { card, player }`: kind check on `EventKind::CardLeftPlay`, owner scope read from the departing card's instance (owners survive zone changes), card filter restricted to the ability's own source (`event.source == Some(source)`). The engine already runs a provenance scan for banished watchers (CR 1.8.2); it extends to `CardLeftPlay` events so a card's own leaves-play ability queues when it leaves play itself. Departure provenance is fixed first: `move_one_card` (effect path) and the command `MoveCard` path previously recorded `source: None` for play-origin departures; both now record the departed object id, consistent with `MoveObject`.

### D2. Card-moved trigger scopes origin and destination zones
`TriggerExpr::CardMoved { from, to, filter }` matches zone-change events — `EventKind::CardMoved` and play-origin `EventKind::CardLeftPlay` — because a play→hand return is a departure in the engine's kind vocabulary. `from`/`to` scope `origin`/`destination` (`None` = any); the filter carries the source relation (`Any`/`Source`/`OtherThanSource` against `event.source`), the moved card's owner, and a kind filter. "Returned to your hand from play" is `from: Play, to: Hand, filter: { source: OtherThanSource, owner: You, kind: Character }`.

### D3. Damage reads as a value, not a characteristic
`ValueExpr::DamageOn { of }` sums `object.damage` over the referenced objects. `Characteristic` stays a closed set of modifiable statistics — damage is not modifiable through modifiers, so it must not join that enum. References resolve like `Stat`'s `of` plus card bindings, requiring each referenced card to be in play (loud error otherwise). Works in effect amounts (dinner bell) and static boost amounts (not again — static amounts evaluate with the static's source as scope source).

### D4. Multi-keyword grants are a new variant, not a widened field
`StaticModifier::GrantKeywords { target, keywords }` alongside `GrantKeyword` keeps every existing card file's serde intact. Keyword evaluation treats each listed keyword exactly like a separate `GrantKeyword` static, preserving CR 8.1.2 dedup/stack semantics and the acyclicity argument (a static only evaluates its target when it grants the queried kind).

### D5. Optional respects the iteration scope
`EffectExpr::Optional`'s chooser becomes `context.iterated_player.unwrap_or(context.controller)`. The continuation already runs with the iterated context, so only the chooser expression was wrong. No schema change; no printed wording has the controller decide per-player options.

### D6. Per-kind play count as an event query
`EventQuery::CountKindPlayedThisTurn { kind }` counts the controller's `PlayedCard` events this turn whose played definition matches the kind (provenance read, like `DidControllerPlayKindThisTurn`). Triggers gate on `ValueComparison(EventCount(...), >=, 2)` with `ConditionTiming::AtTrigger`, so the just-committed play is visible at queue time.

### D7. Owner-of-binding without widening structs
`PlayerRef::OwnerOf(BindingId)` resolves through the resolution context's card bindings and requires the binding to hold exactly one card (mirroring `at_most_cost_of`'s single-card rule). `PlayerRef` drops `Copy`; the ripple is confined to reference-bound reads in `lorcana-core` (clone/deref adjustments) and the untouched CLI still compiles. Trigger scopes reject `OwnerOf` like `Iterated` because queue-time evaluation has no resolution bindings.

### D8. Permission grants are a parallel registry, not a widened prevention
`PermissionGrant::ChallengeReadyCharacters` + `EffectExpr::GrantPermission { target, grant, duration }` + `ModifierRegistry.permission_grants` (a `PermissionModifier` struct mirroring `RuleModifier`'s fields). Prevention stays a closed concept (CR 1.2.2); grants never flow through the prevention checks. `validate_defender` gains the challenger and waives the exerted-defender rejection while the challenger carries an active grant; `other_bodyguard_available` counts a ready Bodyguard as available under the same waiver. Duration semantics are shared with rule modifiers (extraction into common helpers).

### D9. Static ability grants are query-time, not instances
`StaticModifier::GrantAbility { target, ability }` grants a complete **activated** ability while the static's source is in play and its condition holds — evaluated fresh at activation time (the same query-time derivation as keyword statics), so the bearer set tracks the board with no instance lifecycle. The payload resolves from the granting card's definition, following the round-2 grant-payload convention: grant-payload abilities carry an explicit `id` and an empty printed name. Direct activation of an empty-named activated ability is rejected unless an active static grant on that object covers it — a card that merely defines a payload cannot activate it. Grantability of triggered abilities through effects (round 2) is unchanged.

### D10. Carried bindings ride the generated effect
`EffectContext` gains `bindings: BTreeMap<BindingId, Binding>` and `GeneratedEffect` gains the same map. `CreateTrigger` gains `carry_bindings: Vec<BindingId>` (serde default), snapshotted from the resolving context at creation (loud error for an unestablished name), copied into the queued trigger's context, and seeded into the resolver's `ResolutionContext` at bag resolution. Queue-time guards cannot see carried bindings (they evaluate before resolution); the carried effect resolves with them.

### D11. Effect plays name their source zone and exertion
`EffectPlayRestrictions.source_zone` already types the zone; `play_cards_for_effect` drops the hand-only error and validates `location.zone == source_zone` with the playing player as zone owner. `EffectExpr::PlayCards` gains `enter_exerted: bool` (serde default false); an exerted entry sets the object not-ready after the move (drying still applies, mirroring turn-action plays).

## Risks / Trade-offs

- `PlayerRef` losing `Copy` touches several match sites; mitigated by compiling the untouched CLI crate.
- Carried bindings overwrite same-named resolver bindings at bag resolution; names are author-chosen and snapshot-scoped per queued trigger, and the seed happens only when that trigger resolves.
- Command-path departure provenance changes (`source` set where it was `None`); covered by the existing event tests.

## Migration Plan

Additive vocabulary; existing card files parse unchanged. No migration needed.

## Open Questions

- None.
