# Proposal

## Why

Three imported Set 2 cards carry printed abilities the expression vocabulary cannot express today, so their placeholder files cannot be encoded:

- **Bucky – Squirrel Squeak Tutor**: "Whenever you play a Floodborn character, if you used Shift to play them, each opponent chooses and discards a card." The play trigger's `PlayedCardFilter` covers classifications, names, and printed cost only; nothing can ask how the card was played.
- **Basil – Great Mouse Detective**: "If you used Shift to play this character, you may draw 2 cards when he enters play." A `ThisCardPlayed` trigger with the same missing condition.
- **Christopher Robin – Adventurer**: "Whenever you ready this character, if you have 2 or more other characters in play, gain 2 lore." `TriggerExpr` has no ready trigger even though the engine already records `ObjectReadied` events for the Ready step (CR 3.2.1.1) and the `Ready` effect.

`WasPaymentUsed(AlternateCost)` cannot distinguish Shift from Sing (both record an alternate-cost payment), and no predicate or trigger filter exposes which play option a play used. These are general vocabulary gaps: the primitives must exist as typed data before the card-encoding round.

## What Changes

- Record **which play option was used** on every `PlayedCard` event as typed provenance (`PlayOptionKind`: normal, Shift, Sing, free), mirroring how payment provenance is already recorded. Effect-initiated plays record their cost mode; a configured unnamed alternate cost records no named option.
- Expose that provenance to card data in two forms, the way `WasPaymentUsed` is exposed:
  - a `play` field on `PlayedCardFilter`, so `TriggerExpr::CardPlayed` can require the played card to have entered play via a named option (Bucky);
  - a `Predicate::PlayedVia(PlayOptionFilter)` condition, source-scoped, so a `ThisCardPlayed` trigger can require that the source itself was played via a named option (Basil).
- Add `TriggerExpr::ObjectReadied { card, player }`, a typed event predicate over the existing `ObjectReadied` events with source and ownership scoping, mirroring `CharacterQuested` (Christopher Robin).
- Align the `Ready` effect paths with the Ready step: an effect that readies an already-ready object records no event, because no readying happened (CR 3.2.1.1 reads only not-ready objects). Both `Ready` recording sites gate on the exerted-to-ready transition.
- Semantic validation rejects malformed use of the new vocabulary (iterated player scopes, non-source card references on ready triggers) instead of letting them silently never match.

No card files change: the three placeholders are encoded by a later round.

## Capabilities

### Modified Capabilities

- `expression-language`: Adds the play-option condition vocabulary (trigger filter and source-scoped predicate) and the ready trigger to the trigger/condition expression sets.
- `runtime-state`: The event provenance requirement now includes the play option a play used.

## Impact

- `crates/lorcana-core`: `expression/values.rs` (`PlayOptionFilter`, `PlayedCardFilter.play`, `Predicate::PlayedVia`, `TriggerExpr::ObjectReadied`), `expression/cost.rs` (option-to-filter family mapping), `state/events.rs` + `state/game/events.rs` (event provenance), `turn/machine/actions.rs` (turn-action plays record their option), `resolution/machine/effects.rs` (effect plays record their cost mode; ready transition gating), `resolution/machine/mod.rs` (ready transition gating), `resolution/machine/matching.rs` (filter and ready-trigger matching), `state/eval/query.rs` (predicate evaluation).
- `crates/lorcana-cards`: semantic validation for the new trigger variant and predicate.
- Docs: `expression-semantics.md`, `card-schema.md`, `engine-model.md`.
- No `cards/**`, printings, or research snapshots change; `lorcana-cli` is untouched (the importer emits `Unencoded` placeholders for unencodable abilities and needs no new mapping).
