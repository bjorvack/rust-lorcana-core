# Tasks

## 1. Play-option provenance

- [x] 1.1 Add `PlayOptionFilter` (`Normal | Shift | Sing | Free`) to `expression/values.rs` and `PlayOptionKind::family()` in `expression/cost.rs`.
- [x] 1.2 Add `play` (`Option<PlayOptionFilter>`) to `PlayedCardFilter` with serde default/skip.
- [x] 1.3 Add `play_option: Option<PlayOptionKind>` to `EventRecord`; thread it through `record_event_parts`, keep `record_event` passing `None`; update the direct `EventRecord` literals in state tests.
- [x] 1.4 Record `resolved.kind` in `commit_play` (turn-action plays).
- [x] 1.5 Record the cost mode in `play_one_card_for_effect` (`Normal`/`Free`; `None` for a configured `AlternateCost`).
- [x] 1.6 Match `filter.play` against the event's option family in the `CardPlayed` trigger arm before the per-card fold.

## 2. PlayedVia predicate

- [x] 2.1 Add `Predicate::PlayedVia(PlayOptionFilter)` with source-scoped evaluation in `state/eval/query.rs` (source's own `PlayedCard` event, option family match, false without a recorded play).
- [x] 2.2 Accept it in the `lorcana-cards` condition-validation walk (no references inside).

## 3. Ready trigger

- [x] 3.1 Add `TriggerExpr::ObjectReadied { card, player }` mirroring `CharacterQuested`.
- [x] 3.2 Add `ready_trigger_matches`: event-kind gate, player scope via `trigger_player_matches`, source card filter resolved from the event's affected card (not `event.source`).
- [x] 3.3 Gate both `Ready` effect recording sites (clause executor and `ready_selected_objects`) on the exerted-to-ready transition.
- [x] 3.4 Validate: reject iterated player scopes and non-`Source`/`ThisCard` card filters on ready triggers.

## 4. Tests

- [x] 4.1 Turn-machine level, Shift entry: a `CardPlayed` trigger with `play: Shift` fires on a Shift play and not on a base play; a `ThisCardPlayed` + `PlayedVia(Shift)` condition fires only on the Shift entry of the card itself.
- [x] 4.2 Turn-machine level, Sing entry: a Shift-filtered play trigger does not fire when the same watcher watches a sung play (and a Sing filter does).
- [x] 4.3 Turn-machine level, ready: the ready trigger fires on the Ready step and on an effect ready of an exerted object, not on the opponent's ready step, not on readying an already-ready object, and its printed condition (2+ other characters) gates the effect.
- [x] 4.4 Semantic-validation rejections for malformed ready triggers (iterated player, non-source card filter).
- [x] 4.5 Unit coverage for the new expression shapes (serde round-trip of the filter field and the new variants where the existing test modules assert it).

## 5. Docs and gates

- [x] 5.1 Update `docs/expression-semantics.md` (trigger semantics: play-option filter, PlayedVia predicate, ready trigger; event queries provenance note).
- [x] 5.2 Update `docs/card-schema.md` (triggered-ability trigger list mention) and `docs/engine-model.md` (event provenance list, Ready step note).
- [x] 5.3 `openspec validate --all --strict --no-interactive` passes.
- [x] 5.4 Scoped gates green: `cargo test -p lorcana-core`, `cargo clippy -p lorcana-core --all-targets -- -D warnings`, `cargo test -p lorcana-cards --lib`, `cargo clippy -p lorcana-cards --lib -- -D warnings`. No workspace-wide commands (concurrent encoding batch).
