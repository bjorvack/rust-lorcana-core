# Proposal

## Why

Batch 9 of the Set 2 encoding campaign parked 4 cards on new missing engine primitives. House policy is to fix every gap before the next batch:

1. **Discard trigger** — Prince John – Greediest of All ("Whenever your opponent discards 1 or more cards, you may draw a card for each card discarded") needs a trigger watching `EventKind::CardDiscarded`, which is logged but watched by no `TriggerExpr` variant.
2. **Player-lore value** — Lady Tremaine – Overbearing Matriarch ("When you play this character, each opponent with more lore than you loses 1 lore") needs a value reading a **player's** lore score; `ValueExpr`/`Predicate` expose only card characteristics. (The batch-9 note guessed "a character of yours with more lore than you"; the printed text compares player lore, so the value primitive is a player-lore read.)
3. **Exclude-self on play triggers** — Maurice's Workshop ("Whenever you play another item, you may pay 1 {I} to draw a card") fires `CardPlayed(kind: Item)` for its own play; `PlayedCardFilter` has no source exclusion (batch 9 proved the self-fire by test and reverted).
4. **Was-challenged-this-turn filter** — Last Stand ("Banish chosen character who was challenged this turn") needs a state/query filter reading challenge participation during the current turn; `StateFilter` has only Ready/Exerted/Damaged/Undamaged.
5. **Leave-play convention documentation** — batch 8 finding, docs only: banishments record `EventKind::Banished`, which `CardLeftPlay` does not match; "when X leaves play" is the dual occurrence `CharacterBanished(source: Source)` + `CardLeftPlay(card: Some(Source))`. Folding banishment into `CardLeftPlay` is explicitly not wanted because existing dual encodings would double-fire.

## What Changes

- `TriggerExpr::CardDiscarded { filter, player }` watches discard events, one per discarded card, with an optional printed-definition filter (`DiscardedCardFilter`: kind, classifications, name) and an owner scope resolved against the discarded card's **owner** (the event controller names the discarding effect, mirroring the damage victim's scope).
- `ValueExpr::PlayerLore(PlayerRef)` reads a player's current lore total; only single-player scopes are legal (`You`, and `Iterated` inside per-player iteration), anything else fails loudly. Effect-resolution condition/value evaluation now threads the iterated player, so `PlayerLore(Iterated)` and iterated query scopes resolve inside `ForEachPlayer` (the same threading the selection evaluator already did).
- `PlayedCardFilter.source: PlayedCardSource` (`Any`/`Source`/`OtherThanSource`, default `Any`) compares the play event's source object with the watching object, so "another item" is expressible; a source-less floating trigger can never establish the relation and matches nothing. Played-card trigger filters additionally reject reference-derived (`AnyNameOf`) names statically, mirroring the banished-filter rule.
- `StateFilter::ChallengedThisTurn` matches in-play characters that were the **defender** of a challenge declared this turn; game state tracks the defender set, records it at challenge declaration, and clears it at the turn advance.
- Docs: `card-schema.md` documents the leave-play dual-occurrence convention (no behavior change), the new trigger vocabulary, the player-lore value, and the state filter; `expression-semantics.md` and `engine-model.md` cover the new primitives and the per-turn challenge record.

Constraint honored: `crates/lorcana-cli` constructs the touched enums additively and keeps compiling untouched.

## Capabilities

### Modified Capabilities

- `expression-language`: discard triggers, the player-lore value, the played-card source relation, and the challenged-this-turn state filter.
- `runtime-state`: the per-turn challenged-defender record with turn-boundary clearing.

## Impact

- `crates/lorcana-core`: `expression/values.rs`, `state/eval/query.rs`, `state/game/{mod,turn}.rs`, `state/planner/plan.rs`, `resolution/machine/{matching,references}.rs`, `turn/machine/actions.rs`, plus tests.
- `crates/lorcana-cards/src`: `semantic.rs` validation and `diagnostics.rs` (new `invalid-value-player-scope` code).
- Docs: `expression-semantics.md`, `card-schema.md`, `engine-model.md`.
- Untouched: `cards/**`, `crates/lorcana-cards/tests/**`, `crates/lorcana-cli/**`.
