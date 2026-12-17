# Proposal

## Why

The round-3 encoding batches parked ~15 printed cards on 11 missing engine primitives. House policy is to fix every gap before the next encoding batch:

1. **Leaves-play trigger** — Merlin Crab/Goat/Rabbit/Squirrel print ONE ability with two trigger events ("When you play this character and when he leaves play"). `EventKind::CardLeftPlay` is recorded but `TriggerExpr` cannot watch it.
2. **Card-moved trigger with destination scoping** — Merlin – Shapeshifter ("Whenever one of your other characters is returned to your hand from play") needs from-zone/to-zone plus owner scoping over zone-change events.
3. **Damage-count value** — Dinner Bell ("Draw cards equal to the damage on chosen character") and Donald Duck – Not Again ("+1 {L} for each 1 damage on him") need a value that reads an object's current damage; `Characteristic`/`Projection` expose only Strength/Willpower/Lore/Cost.
4. **Two-keyword static grants** — Noi – Orphaned Thief prints ONE static granting Resist +1 **and** Ward; `StaticModifier::GrantKeyword` holds a single keyword and splitting the ability trips `DuplicateAbilityName`.
5. **Per-player Optional chooser** — Donald Duck – Perfect Gentleman ("each player may draw a card"): `EffectExpr::Optional` hardwires the chooser to the effect controller, so inside `ForEachPlayer` player 1 decides for player 2.
6. **Per-kind play counting** — Minnie Mouse – Wide-Eyed Diver ("Whenever you play a second action in a turn"): `CountEvents(PlayedCard)` counts every kind and `DidControllerPlayKindThisTurn` is boolean-only.
7. **Owner-of-bound-card player ref** — Judy Hopps – Optimistic Officer ("Its player draws a card") needs a player reference resolving a bound card's owner; `Draw` rejects `PlayerRef::Any`.
8. **Permission-grant modifier** — Cinderella – Stouthearted ("may challenge ready characters this turn"): rule modifiers can only DENY permissions (Set-false); nothing can permit a normally-illegal action.
9. **Continuous static ability grants** — Cogsworth – Talking Clock ("Your characters with Reckless gain '{E} — Gain 1 lore'") needs a static that grants a complete activated ability while its condition holds.
10. **Floating EndOfTurn trigger carrying a binding** — Madam Mim – Rival of Merlin ("At the end of the turn, banish them"): generated triggers resolve with a fresh `EffectContext`, so bindings captured earlier in the turn do not carry.
11. **Effect plays from non-hand zones** — Mufasa – Betrayed Leader and Mulan – Reflecting play a revealed deck-top card; `play_cards_for_effect` is hand-only and effect plays cannot enter play exerted.

## What Changes

- `TriggerExpr::CardLeftPlay { card, player }` watches departure events with the round-2 `ObjectReadied`/`CharacterDamaged` scoping pattern; departure provenance now names the departed object for effect-path and command-path moves, and the leaves-play watcher scan covers them like banished triggers.
- `TriggerExpr::CardMoved { from, to, filter }` watches zone-change events (`CardMoved` and play-origin `CardLeftPlay`) with origin/destination zone scoping and a `MovedCardFilter` (source relation, owner, kind).
- `ValueExpr::DamageOn { of }` sums the damage on referenced in-play objects, usable in effect amounts and static boost amounts.
- `StaticModifier::GrantKeywords { target, keywords }` grants several keywords from one named static; `GrantKeyword` stays for existing files.
- `EffectExpr::Optional` offers the choice to the iterated player inside per-player iteration.
- `EventQuery::CountKindPlayedThisTurn { kind }` counts the controller's plays of one card kind this turn; conditions gate triggers on the count.
- `PlayerRef::OwnerOf(BindingId)` resolves a single-card binding's owner for single-player operations (drop `Copy` from `PlayerRef`); trigger scopes reject it like the iterated player.
- `EffectExpr::GrantPermission { target, grant, duration }` with `PermissionGrant::ChallengeReadyCharacters` permits the bearer to challenge ready characters; a state permission-grant registry mirrors rule modifiers and waives the exerted-defender check (including the Bodyguard limiter) while active.
- `StaticModifier::GrantAbility { target, ability }` grants a complete activated ability while the static's condition holds, re-evaluated at query time from the granting card's definition; grant-payload activated abilities carry an empty printed name and are never activated directly except through an active grant.
- `EffectExpr::CreateTrigger` gains `carry_bindings`; the generated effect and the queued trigger's `EffectContext` snapshot the named bindings, and bag resolution seeds them into the resolving resolver.
- `EffectExpr::PlayCards` gains `enter_exerted` and `source_zone` generalizes beyond the hand (deck-top plays).

Constraint honored: `crates/lorcana-cli` constructs `CardQuery` literals and `EffectExpr`/`TriggerExpr` enum variants additively; `PlayerRef` losing `Copy` requires only clone/deref adjustments at reference-bound reads, verified by compiling the untouched CLI crate.

## Capabilities

### Modified Capabilities

- `expression-language`: leaves-play and card-moved triggers, damage-count value, multi-keyword static grants, per-kind play count, owner-of-binding player ref, permission grants, static ability grants, carried trigger bindings, deck-zone effect plays with enter-exerted.
- `effect-resolution`: per-player Optional chooser; binding-carrying generated triggers; zone-generalized effect plays.
- `runtime-state`: permission-grant modifiers; binding snapshots on generated effects and bag contexts.
- `turn-actions`: challenging ready characters under an active permission grant; activation of statically granted abilities.

## Impact

- `crates/lorcana-core`: `expression/{values,ability,effects}.rs`, `state/{modifier,queue}.rs`, `state/game/{mod,events,effects,objects}.rs`, `state/eval/{query,liveness,characteristics}.rs`, `resolution/machine/{mod,matching,triggers,choices,effects}.rs`, `turn/machine/actions.rs`.
- `crates/lorcana-cards/src`: semantic validation for the new vocabulary.
- Docs: `expression-semantics.md`, `engine-model.md`, `card-schema.md`.
- Untouched: `cards/**`, `crates/lorcana-cards/tests/**`, `crates/lorcana-cli/**`.
