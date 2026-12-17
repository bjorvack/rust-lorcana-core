# Design

## Context

Batch 9 parked 4 cards on missing primitives. This change follows the round-1–3 pattern: typed vocabulary variants over recorded event provenance, loud failures on unsupported use, and validation in `lorcana-cards` so malformed data fails at load.

## Goals / Non-Goals

- Goals: the four parked cards' printed shapes become expressible with typed primitives; serde compatibility for existing card files; the leave-play convention documented so card authors do not re-litigate it.
- Non-Goals: batch ("1 or more cards") discard counting — see D6; cost-discard event recording — see D6; challenge-participation roles beyond the defender.

## Decisions

### D1. Discard trigger mirrors the damage/departure pattern
`TriggerExpr::CardDiscarded { filter, player }`: kind check on `EventKind::CardDiscarded`, the affected card derived from the event's `affected_cards`, and the `player` scope resolved via `trigger_player_matches` against the discarded card's **instance owner** — the event's controller names the discarding effect (Daisy-style iteration makes it the discarder, a direct effect does not), so the owner is the only stable answer for "your opponent discards". The optional `DiscardedCardFilter` carries kind/classifications/name only: a discarded card keeps its instance but has no object, so no state/stat/keyword filters exist (unlike banishment, discard events carry no keyword snapshot). One event is recorded per discarded card (`discard_cards` loops), so a batch discard is one trigger opportunity per card.

### D2. Player lore is a value with single-player scopes only
`ValueExpr::PlayerLore(PlayerRef)` reads `resources.lore`. `You` resolves to the evaluating controller and `Iterated` to the per-player iteration's player; `Opponent`/`Any` have no single answer (the engine does not assume two players) and `OwnerOf` never resolves in a value position — all three fail loudly at evaluation and are rejected statically with the new `invalid-value-player-scope` diagnostic. Lady Tremaine's wording is a `ValueComparison(PlayerLore(Iterated), >, PlayerLore(You))` inside `ForEachPlayer { players: AllOpponents }`.

To make that evaluation work, the resolution machine's `evaluate_value`/`evaluate_condition` now thread `context.iterated_player` into the `EvalScope` (`.with_iterated`), matching what the selection evaluator already did. Without it, an `If` inside `ForEachPlayer` could not resolve `Iterated` in any condition — the printed Tremaine shape and iterated query scopes both need it.

### D3. The play-trigger source relation rides the event source, mirroring the banished filter
`PlayedCardFilter.source: PlayedCardSource` (`Any` default) is an event-level check in `card_played_trigger_matches`: `played_by_source = source.is_some() && event.source == source` (a play event's source is the in-play object the play created). `OtherThanSource` requires `source.is_some() && !played_by_source`, mirroring `BanishedCardFilter::OtherThanSource`: a floating trigger with no source object matches **nothing** rather than everything, because "another X" without a known X is unanswerable. The plain (filter-less or `Any`) form is untouched. As a side effect of the same review, played-card trigger filters now statically reject `NameMatchMode::AnyNameOf` names — the runtime already failed loudly on them; the banished-filter rule now applies at load time too.

### D4. Challenged-this-turn tracks defenders, cleared at the turn advance
`GameState.challenged_this_turn: BTreeSet<ObjectInstanceId>` records the **defender** at challenge declaration (CR 4.6.4) and `advance_turn` clears it. Only defenders are tracked: the printed wording (Last Stand) asks who *was challenged*; a challenger-side variant can be added when a printed card needs it. `StateFilter::ChallengedThisTurn` reads the set in the state engine's state-filter match, the `SourceState` predicate, and the payment planner's candidate filter (the planner signature gains the state it already holds).

### D5. Validation rounds out the new vocabulary
- `CardDiscarded`: `validate_trigger_player_scope` rejects `Iterated`/`OwnerOf`; a `DiscardedCardFilter` name of `AnyNameOf` is rejected like the banished-filter rule.
- `PlayerLore`: single-player scopes only (see D2).
- `StateFilter::ChallengedThisTurn` needs no static rejection: it is only meaningful over in-play objects, which the runtime enforces by requiring an object for state filters.

### D6. Known gaps, stated rather than hidden
- Prince John prints "draw a card for each card discarded" over a "1 or more cards" batch. Per-card events give the right total for effect discards, but they are separate trigger opportunities: a once-per-turn gate or a "the Nth discard" gate would count each card, not each discard event. Encoding prince-john faithfully needs either an event-card-count value (cards discarded by the triggering event) or an explicit batch trigger — deferred until that batch runs, per the task's note.
- A discard applied as a **cost** records only `PaymentApplied`, no `CardDiscarded` event. Prince John's trigger observes effect discards only until cost discards record the event.

## Risks / Trade-offs

- `PlayedCardFilter` gained a field: the three test-side struct literals and the runtime match were updated; existing card files are unaffected (serde default `Any`).
- Threading the iterated player into condition/value evaluation widens what iterated scopes can do inside `ForEachPlayer`; this matches the documented per-player semantics and existing selection behavior.
