# Design

## Context

Round 1 landed play-option provenance and the ready trigger. The second encoding batch hit eight gaps. The binding constraint discovered during design: `lorcana-cli` (off-limits this round) constructs `CardQuery`, `PrintedCostFilter`, and `TriggeredAbility` struct literals and would fail to compile if those structs gained fields, so every schema change is shaped as either a new enum variant or a field on a struct cli never constructs.

What exists and is reused unchanged: `ObjectReadied` trigger matching (the round-1 template for event-trigger scoping), the replacement proposal checkpoint in `run_cursor_work` (which already has the clause and resolution context in hand before `applicable_replacements`), `EffectContext` as the per-clause evaluation carrier, `AbilityInstance` identity for usage receipts, and the banished-watcher snapshot that lets a banished card's abilities still see its own banishment event.

## Goals / Non-Goals

**Goals:**

- Fix the player-relative-duration controller bug with a regression test written first.
- Eight cards' printed texts become expressible as typed data, no card-ID branching, no text parsing.
- Keep `lorcana-cli` compiling without edits.
- Fail loudly: unsupported uses are validation diagnostics or engine errors, never silent no-ops.

**Non-Goals:**

- Encoding the cards (concurrent card batch).
- Generalizing replacement evaluation beyond damage-shaped proposed events.
- Dynamic amounts on `PrintedCostFilter` (the bound ceiling lives on `EffectPlayRestrictions` instead).
- Granted non-triggered abilities doing anything at runtime (unchanged; validation steers encoders to triggered grants).

## Decisions

### 1. Modifier controller is an explicit creation parameter (bug fix)

`add_modifier` and `add_rule_modifier` took the controller from the generated-effect record and fell back to `players.active()` when `source` was `None` — and the machine always passes `None`. The machine knows the effect controller (`context.controller`), so both functions take `controller: PlayerId` explicitly (mirroring `grant_keyword`), and the fallback disappears. Turn-relative durations (`UntilStartOfNextTurn`, `DuringNextTurn`) then anchor to the effect controller via the already-stored `Modifier.controller` / `RuleModifier.controller` and `resolve_duration_player`. Regression test first at the turn-machine level: a Start-of-Turn trigger on the opponent's turn grants "until the start of your next turn" and must expire at the controller's next turn, not the opponent's.

### 2. Damage triggers mirror `ObjectReadied`

- `TriggerExpr::CharacterDamaged { card, victim }` — matches `EventKind::DamageDealt`; `victim` scopes the damaged card's **owner** (resolved from the affected card's instance, not `event.controller`, which names the damage source's controller); `card` supports `Source`/`ThisCard` only, like ready triggers.
- `TriggerExpr::DamageRemoved { card, player }` — matches `EventKind::DamageRemoved`; `player` scopes `event.controller` (the remover) via `trigger_player_matches`, because removal events' controller is the effect that removed.
- Validation rejects iterated player scopes and non-source card references on both.

### 3. Proposed-event facts ride the evaluation scope

The proposal checkpoint in `run_cursor_work` already holds the clause about to execute. A small derivation turns damage-shaped clauses into `ProposedEventFacts { kind, victims: Vec<ObjectInstanceId>, amount: Option<i64> }` (`PutDamage` → `DamageDealt`, `RemoveDamage` → `DamageRemoved`; other clauses yield `None`, which is not an error — most events have no damage shape). The facts are attached to `EvalScope` as `proposed_event`:

- `Predicate::ProposedEvent { kind, victim }` matches the proposed kind and lets `victim` be an optional `CardQuery` over the victim objects' top cards (any-victim semantics; a node is rewritten whole).
- `ValueExpr::ProposedEventAmount` reads the proposed amount and fails loudly outside a proposed-event scope.
- Both evaluate `Ok(false)`/error respectively when no proposed event is in scope; lorcana-cards validation restricts `ProposedEvent` predicates to replacement `applies_to` so the false case cannot hide a mis-encoded trigger or duration condition.

When a replacement rewrites a node, the facts travel on the rewrite frame's `EffectContext` (new `proposed_event` field), so the rewrite's `ProposedEventAmount` resolves while it executes. `EventKind` is reused as the fact's kind — it is the same closed set the recorded events use.

### 4. The challenge window is state, the condition is a predicate

`GameState` gains `challenge: Option<ActiveChallenge { challenger, defender }>`, set when a challenge declaration commits and cleared at the challenge end step (CR 4.6.7) — the same window `ChallengeStep` already drives, but visible to state-driven evaluation (statics cannot see machine stages). `Predicate::InChallenge(ChallengeRole)` holds when the evaluation scope's source object is the recorded challenge's participant in that role; without a source in scope or without an active challenge it is false. "While this character is being challenged" encodes as `InChallenge(Defender)`, "while challenging" as `InChallenge(Challenger)`.

### 5. Granted abilities carry their payload, anchored to their grant

`AbilityInstance` gains `granted: Option<AbilityExpr>` and `grant_effect: Option<EffectInstanceId>`. At grant time the machine resolves the `AbilityId` against the granting card's definition (loud `Unsupported` error when the granting card does not define it) and stores the full ability. Trigger scanning changes in two places:

- the in-play scan reads granted triggered payloads from the object's ability instances in addition to the definition, skipping grants whose `grant_effect` is no longer live;
- the banished-watcher snapshot includes granted payloads read from the ability-instance table, which — unlike the in-play object list — still holds them during the banish batch; `cleanup_object_abilities` stops deleting granted instances so the bearer's banishment can trigger them, and they are instead swept when their `grant_effect` expires (`expire_generated_effects`).

Usage receipts key on the granted instance's `AbilityInstanceId`, so once-per-turn policies work per grant. The granted trigger's source is the bearer object for matching (`TriggerExpr` source filters), matching CR 6.1.13's "the granted ability's source is the bearer".

### 6. Any-of static targets instead of a `CardQuery` field

`CardQuery` cannot gain a field (cli constructs it literally). `StaticTarget` gains `AnyOf(Vec<CardQuery>)`: a static modifier applies when **any** sub-query matches, each evaluated through the existing `static_query_matches` path (owner scoping, conditions, and per-card matching unchanged). Grand Duke encodes one named static with four single-classification sub-queries, which also dissolves the `DuplicateAbilityName` problem. Validation walks every sub-query's references and rejects an empty `AnyOf` (it could never match).

### 7. Bound printed-cost ceiling on `EffectPlayRestrictions`

`PrintedCostFilter` cannot gain a field (cli constructs it). `EffectPlayRestrictions` (never constructed by cli) gains `at_most_cost_of: Option<BindingId>`: the candidate's printed cost must be less than or equal to the printed cost of the single bound card's definition. The check resolves the binding through the resolution context and fails loudly on a missing or multi-card binding. It composes with `printed_cost` (both must hold); `PrintedCostFilter`'s serde shape is untouched.

## Risks / Trade-offs

- [Proposed-event facts are derived from the clause, not from a real proposal] → damage is the only event shape replacements rewrite today; the derivation is total (returns `None` for other clauses) and the comment in `replacements.rs` about richer event descriptions narrows instead of widening.
- [Granted instances outliving their object until the next sweep] → scans filter by in-play presence (normal events) or the banish batch (provenance), so a lingering instance cannot fire spuriously; the sweep at `expire_generated_effects` bounds storage.
- [`EffectContext` gains a field] → all construction sites updated mechanically; the field defaults to `None` everywhere except the rewrite path.

## Migration Plan

Additive only; existing card files and RON shapes are unchanged. The one behavioral fix (modifier controller) is covered by a regression test written before the fix.
