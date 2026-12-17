# Tasks

## 1. Discard trigger

- [x] 1.1 Add `DiscardedCardFilter { kind, classifications, name }` and `TriggerExpr::CardDiscarded { filter, player }`; match `CardDiscarded` events with owner scoping via `trigger_player_matches` and printed-definition filters.
- [x] 1.2 Validate: iterated/binding player scopes rejected, reference-derived names rejected.
- [x] 1.3 Tests: an opponent-scoped trigger fires for the opponent's effect discard and not the controller's own; scope-less matches any owner; the kind filter reads the discarded definition; validation rejects malformed scopes.

## 2. Player-lore value

- [x] 2.1 Add `ValueExpr::PlayerLore(PlayerRef)`; evaluate `You` and `Iterated` (inside per-player iteration), failing loudly for `Opponent`/`Any`/`OwnerOf`.
- [x] 2.2 Thread the iterated player into effect-resolution condition/value evaluation (`.with_iterated`), matching the selection evaluator.
- [x] 2.3 Validate: multi-player and binding-derived scopes rejected with `invalid-value-player-scope`; `You`/`Iterated` accepted.
- [x] 2.4 Tests: `You` reads the controller's total, `Iterated` reads the iteration player, a `PlayerLore(Iterated) > PlayerLore(You)` comparison holds, and unsupported scopes error.

## 3. Exclude-self on play triggers

- [x] 3.1 Add `PlayedCardSource` and `PlayedCardFilter.source`; compare the play event's source with the watching object in `card_played_trigger_matches` (OtherThanSource matches nothing without a source).
- [x] 3.2 Validate: reference-derived names in played-card filters rejected statically; the source relation accepted.
- [x] 3.3 Tests: an item watcher's own play does not fire an OtherThanSource trigger, another item's play does, a source-less floating form never matches, and the plain filter-less form is unaffected.

## 4. Was-challenged-this-turn filter

- [x] 4.1 Add `StateFilter::ChallengedThisTurn`; track `GameState.challenged_this_turn` (defenders) at challenge declaration and clear it at the turn advance.
- [x] 4.2 Evaluate the filter in the state engine's state-filter match, the `SourceState` predicate, and the payment planner's candidate filter.
- [x] 4.3 Tests: a banish selection offers only the character challenged this turn (behavior test through the turn machine), a character not challenged is not offered, the record clears at the next turn, and the source-state predicate reads the same set.

## 5. Documentation

- [x] 5.1 Document the leave-play convention in `docs/card-schema.md`: dual occurrence `CharacterBanished(source: Source)` + `CardLeftPlay(card: Some(Source))`; folding banishment into `CardLeftPlay` is not wanted (existing dual encodings would double-fire).
- [x] 5.2 Document the discard trigger, played-card source relation, player-lore value, and state filter in `docs/expression-semantics.md` and `docs/card-schema.md`; document the per-turn challenge record in `docs/engine-model.md`.

## 6. Gate

- [x] 6.1 `cargo fmt --all`, then `./scripts/check.sh` green.
