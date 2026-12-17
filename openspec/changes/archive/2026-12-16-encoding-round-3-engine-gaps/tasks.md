# Tasks

## 1. Leaves-play trigger

- [x] 1.1 Add `TriggerExpr::CardLeftPlay { card, player }`; match `CardLeftPlay` events with source-card and owner scoping.
- [x] 1.2 Extend the leaves-play watcher scan (the banished-scan pattern) to `CardLeftPlay` events; record the departed object id in effect-path (`move_one_card`) and command-path (`MoveCard`) departure provenance.
- [x] 1.3 Validate: source-only card references, no iterated player scope.
- [x] 1.4 Tests: a source-scoped trigger fires when its own card leaves play (effect move), does not fire for another card's departure, and validation rejects malformed scopes.

## 2. Card-moved trigger with destination scoping

- [x] 2.1 Add `MovedCardSource`, `MovedCardFilter`, and `TriggerExpr::CardMoved { from, to, filter }`; match zone-change events (`CardMoved`, play-origin `CardLeftPlay`) with origin/destination zone, owner, kind, and source-relation scoping.
- [x] 2.2 Validate: iterated owner scopes rejected.
- [x] 2.3 Tests: play-to-hand return of another character fires with `OtherThanSource`; the watcher's own return does not; hand-to-deck moves do not match a `from: Play` scope.

## 3. Damage-count value

- [x] 3.1 Add `ValueExpr::DamageOn { of }`; evaluate over referenced in-play objects (Source/ThisCard and bindings), failing loudly for references off play.
- [x] 3.2 Validate the reference in card files.
- [x] 3.3 Tests: draw count equal to damage (dinner-bell shape); static +1 {L} per damage (not-again shape); zero damage reads zero.

## 4. Two-keyword static grants

- [x] 4.1 Add `StaticModifier::GrantKeywords { target, keywords }`; keyword evaluation handles both grant variants identically.
- [x] 4.2 Validate: non-empty list; reuse the granted-keyword value checks.
- [x] 4.3 Tests: one static grants Resist +1 and Ward while its condition holds and neither when it fails.

## 5. Per-player Optional chooser

- [x] 5.1 Offer `EffectExpr::Optional` to the iterated player inside per-player iteration.
- [x] 5.2 Test: `ForEachPlayer` over both players with an optional iterated draw asks each player in turn; a decline by player one does not decide player two.

## 6. Per-kind play counting

- [x] 6.1 Add `EventQuery::CountKindPlayedThisTurn { kind }` counting the controller's matching plays this turn.
- [x] 6.2 Test: a trigger conditioned on the count reaching two fires on the second ACTION play and not on a second character play.

## 7. Owner-of-bound-card player ref

- [x] 7.1 Add `PlayerRef::OwnerOf(BindingId)` (dropping `Copy`); resolve through the resolution context's card bindings, requiring exactly one card.
- [x] 7.2 Thread the resolution context into `resolve_player`/`resolve_chooser`; fix the reference-bound read sites.
- [x] 7.3 Validate: `OwnerOf` is invalid in trigger player scopes, like the iterated player.
- [x] 7.4 Tests: "its player draws a card" after banishing a chosen item draws for the item's owner; an empty or multi-card binding fails loudly; validation rejects the scope in triggers.

## 8. Permission-grant modifier

- [x] 8.1 Add `PermissionGrant` and `EffectExpr::GrantPermission { target, grant, duration }`; state gains a permission-grant registry with rule-modifier duration semantics.
- [x] 8.2 Waive the exerted-defender requirement (and the ready-Bodyguard limiter) while the challenger carries an active `ChallengeReadyCharacters` grant.
- [x] 8.3 Validate the clause (target reference, duration).
- [x] 8.4 Turn-action tests: the grant lets a ready character be challenged this turn; the grant expires at the next turn; without the grant the rejection stands.

## 9. Continuous static ability grants

- [x] 9.1 Add `StaticModifier::GrantAbility { target, ability }`; the granted activated ability's payload resolves from the granting card's definition at query time.
- [x] 9.2 Activation accepts statically granted abilities; empty-named (grant-payload) activated abilities cannot be activated directly except through an active grant covering the object.
- [x] 9.3 Validate: the referenced ability exists on the definition and is activated; the target scope reads like other statics.
- [x] 9.4 Tests: a Reckless bearer activates "{E} — Gain 1 lore"; the granter without Reckless cannot; the grant disappears when the granter leaves play.

## 10. Floating trigger carrying a binding

- [x] 10.1 Add `EffectContext.bindings` and `GeneratedEffect.bindings`; `EffectExpr::CreateTrigger` gains `carry_bindings`, snapshotted at creation and seeded into the resolving resolver at bag resolution.
- [x] 10.2 Validate: carried binding names must be established earlier in the effect.
- [x] 10.3 Test: select two characters, create an EndOfTurn banish trigger carrying the binding; driving to end of turn banishes exactly the bound characters.

## 11. Effect plays from non-hand zones

- [x] 11.1 Generalize `play_cards_for_effect` beyond the hand via `restrictions.source_zone`; add `EffectExpr::PlayCards.enter_exerted` and exert entering characters.
- [x] 11.2 Tests: playing a bound deck-top character for free and exerted enters play exerted with a `Free` play event; a deck-top song plays for free and resolves as nested work.

## 12. Gates and docs

- [x] 12.1 Update `docs/expression-semantics.md`, `docs/engine-model.md`, `docs/card-schema.md`.
- [x] 12.2 `openspec validate --all --strict --no-interactive`, `cargo test -p lorcana-core`, `cargo test -p lorcana-cards --lib`, clippy on both crates.

## 13. Addendum: batch-7 follow-ups

- [x] 13.1 Challenge-damage replacement checkpoint: the Challenge step proposes each side's damage event (pre-Resist amount) to typed replacements, parks a hit in `ChallengeStep::DamageRewrites`, and drains one rewrite per pass as machine effect work with the replacement's source/controller and proposed facts in context.
- [x] 13.2 Per-replacement applicability scope: each candidate evaluates with its own source/controller; shared `replacement_applies_to_facts` for the turn-machine path.
- [x] 13.3 `TriggerExpr::DamageRemoved.card` retyped to `Option<Box<CardQuery>>`; matching validates the healed in-play card (owner scope against the healed card's owner, remaining filters on live state); semantic validation requires the Play zone.
- [x] 13.4 `ChallengeDeclared` participation gains `ControlledChallenger`/`ControlledDefender` for whole-board wordings; matching resolves both controllers at declaration.
- [x] 13.5 Query references to a dissolved source degrade to an empty card set in query evaluation; `Stat`/`DamageOn` reads keep failing loudly.
- [x] 13.6 Tests: machine (challenge-damage rewrite, opponent-sourced you-scope, DamageRemoved query scoping, dissolved-source degrade), turn-action (challenge rewrite end to end), semantic (Play-zone rejection, ControlledChallenger acceptance).
- [x] 13.7 Docs: `expression-semantics.md` (DamageRemoved query scoping, dissolved-source degrade), `engine-model.md` (challenge checkpoint, fixed rewrite order, CR 6.5.3 tracked limitation).
- [x] 13.8 Gates: `openspec validate --all --strict --no-interactive`, package tests, clippy both crates, rustfmt.
