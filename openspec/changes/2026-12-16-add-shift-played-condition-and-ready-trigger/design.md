# Design

## Context

Three Set 2 placeholders need two expression primitives: a "used Shift to play" condition and a ready trigger. The prior batch established the failure shape: `PlayedCardFilter` covers classifications/name/cost only, `WasPaymentUsed(AlternateCost)` cannot distinguish Shift from Sing, and `TriggerExpr` has no ready variant although `EventKind::ObjectReadied` already flows through trigger scanning.

What exists and is reused unchanged: `PlayOptionKind` already distinguishes Normal/Shift/Sing/Free and is available at both play-commit sites (`ResolvedPlayOption.kind` for turn actions, `EffectPlayCost` for effect plays); `commit_play` and `play_one_card_for_effect` already record `PlayedCard` events with typed provenance fields; the Ready step already records `ObjectReadied` only for objects that actually transition; trigger scanning runs on every committed event, so new `TriggerExpr` variants need no scanner changes; `Predicate::EventMatches` established that conditions may read event history.

## Goals / Non-Goals

**Goals:**

- A card can distinguish a Shift play from a base play and from a Sing play, both on other cards' plays (Bucky) and on its own play (Basil).
- A card can trigger on its object being readied, scoped to who readied it (Christopher Robin).
- General primitives only: no Shift-specific hack, no card-ID branch, no text parsing.
- Fail loudly: malformed uses of the new vocabulary are validation errors, never silent no-matches.

**Non-Goals:**

- Encoding the three cards (a later round does that).
- New play options beyond today's closed set (base play, Shift, Sing, free).
- Free-play vs alternate-cost nuances beyond what the existing `EffectPlayCost` modes record.
- Draft/import mapping: `import-set` emits `Unencoded` placeholders for these abilities; no importer change is needed for the vocabulary to exist.

## Decisions

### 1. The play option is `PlayedCard` event provenance

`EventRecord` gains `play_option: Option<PlayOptionKind>`, set on every `PlayedCard` event and `None` on every other kind, exactly like `payment` and `challenge` provenance fields:

- **Turn-action plays** record `resolved.kind` — the announced option (CR 4.3.2.2), so a Shift play is distinguishable from a normal play of the same card and from a sung song.
- **Effect-initiated plays** (`PlayCards`) record their cost mode: `Normal` mode records `Normal`, `Free` mode records `Free`, and a configured `AlternateCost` records `None` — the effect paid an unnamed cost expression, not one of the card's named options, so no named-option filter may match it. Non-matching is the correct, safe outcome; it is not a silent no-op of an effect.

The event is the right carrier because both exposures below read the play moment, and the trigger scan already evaluates against events. Storing the full `PlayOptionKind` (with its target requirement) keeps provenance fidelity for future filters while today's filters compare the option family.

### 2. Two exposures of one recorded fact, mirroring `WasPaymentUsed`

- **`PlayedCardFilter.play: Option<PlayOptionFilter>`** — an event-scoped filter, checked in the `CardPlayed` trigger arm before the per-card definition filters. The new `PlayOptionFilter` enum (`Normal | Shift | Sing | Free`) is a filter over the option *family*: any Shift target requirement or cost matches `Shift`. It is deliberately not `PlayOptionKind` itself — a filter has no use for a target requirement, and reusing the richer type would force authors to write meaningless parameters. `PlayOptionKind::family()` provides the mapping at the matching seam.
- **`Predicate::PlayedVia(PlayOptionFilter)`** — a source-scoped condition: true when the source object's own play (the `PlayedCard` event whose `source` is the evaluated source) used an option of the filter family, false when the source has no recorded play. A card is played once per object lifetime, so "most recent" and "the" play coincide; a card that left play and returned carries a fresh object identity and therefore its newest play. The evaluation reads the event log exactly like `EventMatches` predicates, works at every condition timing (`AtTrigger` reads the just-committed event; `AtResolution`/`Intervening` re-read the same log entry), and needs no reference parameters, so Basil's wording maps one-to-one.

Why two exposures instead of one predicate: Bucky's condition is about the **triggering card** ("them"), which a source-scoped predicate cannot reach — conditions evaluate against the ability's source, not the event. The filter reads the event directly. Basil's condition is about the **source itself**, which the predicate expresses without extending `ThisCardPlayed` (extending that variant's serde shape would break every existing card file that writes bare `ThisCardPlayed`).

### 3. Ready trigger mirrors `CharacterQuested`

`TriggerExpr::ObjectReadied { card: Option<Box<ReferenceExpr>>, player: Option<PlayerRef> }` subscribes to `EventKind::ObjectReadied`:

- The `player` scope (mirroring quest's) compares the event's controller — the active player in the Ready step (CR 3.2.1.1), the effect controller for an effect ready — relative to the watching ability's controller, so "whenever **you** ready this character" does not fire when an opponent's effect readies it.
- The `card` filter accepts `Source`/`ThisCard` only. The readied object is derived from the event's affected card, not from `event.source`: the direct `Ready` clause records the *ability's* source as the event source (the generic provenance shape), so the affected card is the only uniform link to the readied object across both recording sites. Anything else is a validation error (decision 5) rather than a silent never-match, unlike quest's permissive runtime shape — new vocabulary fails loudly.
- No kind restriction: items and locations are also readied objects; only questing is character-only.
- Ink readies record no events today (ink is not an in-play object), so they cannot fire the trigger.

Timing needs no new machinery: the Ready step's game-state check queues the trigger (CR 3.2.1.4) and the Set-step bag drain resolves it (CR 3.2.2.3) — the same path start-of-turn triggers already use.

### 4. An effect readying an already-ready object is not a readying

The Ready step readies only objects that are not ready. The two `Ready` effect paths (`EffectExpr::Ready` in the clause executor and `ready_selected_objects` behind the selection choice) currently record `ObjectReadied` for already-ready objects, which would fire "whenever you ready" triggers without a readying having happened. Both sites now gate on the exerted-to-ready transition. This is an alignment, not a behavior change to readying itself: the state result is identical, only the phantom event disappears.

### 5. Validation

`lorcana-cards` semantic validation rejects, with stable diagnostics:

- an `ObjectReadied` trigger scoped to `PlayerRef::Iterated` (triggers match events outside per-player iteration — the established rule for every scoped trigger);
- an `ObjectReadied` trigger whose card filter is anything but `Source`/`ThisCard` (it could never match; report instead of silently dropping).

`Predicate::PlayedVia` and `PlayedCardFilter.play` carry no references, so they add no reference-validation surface.

## Risks / Trade-offs

- [Event record grows another field] → One `Option` field, `None` for 20 of 21 event kinds; `record_event` callers keep compiling through the convenience wrapper and only the two play-commit sites set it.
- [Predicate reads the whole event log] → The scan is the established cost of every historical predicate (`EventMatches`, `WasPaymentUsed`); the predicate can short-circuit on the newest matching event because a played event for a source object is unique per object lifetime.
- [Effect `AlternateCost` plays match no named filter] → Correct by construction: no named option was announced (CR 4.3.2.2). A future named effect play would extend `EffectPlayCost`, not this field.
- [Transition gating changes existing event traces] → Only removes events for ready calls that changed nothing; existing tests assert readying after exertion, which still records.

## Migration Plan

Single engine + validation change; no data migration, no card files change. Scoped gates only (the Set 2 encoding batch runs concurrently): `cargo test -p lorcana-core`, `cargo clippy -p lorcana-core --all-targets`, `cargo test -p lorcana-cards --lib`, `cargo clippy -p lorcana-cards --lib`, `openspec validate --all --strict`.

## Open Questions

None.
