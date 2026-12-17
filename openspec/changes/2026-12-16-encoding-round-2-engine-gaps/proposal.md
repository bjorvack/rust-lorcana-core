# Proposal

## Why

The card-encoding campaign surfaced eight gaps. One is a correctness bug; seven are missing expression vocabulary that blocks encoding real printed cards:

- **Dopey – Always Playful** ("+1 {S} until the start of your next turn") exposed a controller bug: `add_modifier` derives the duration's controller from the generated effect and otherwise falls back to `players.active()` (`state/game/effects.rs`), so an effect that resolves during the opponent's turn anchors `UntilStartOfNextTurn(You)` to the opponent's next turn and the boost wrongly persists through the controller's own next turn (CR 3.2.1.3, CR 6.1.13: "your next turn" is the effect controller's next turn).
- **Beast – Relentless** ("Whenever an opposing character is damaged") needs a damage-taken trigger; `EventKind::DamageDealt` is recorded but unwatchable.
- **Grand Pabbie – Oldest and Wisest** ("Whenever you remove 1 or more damage from a character") needs a damage-removed trigger; `EventKind::DamageRemoved` is recorded but unwatchable.
- **Beast – Selfless Protector** ("If a character of yours would be dealt damage, remove that much damage from this character instead") needs replacement predicates that can see the proposed event's kind, victim, and amount — today `applies_to` evaluates with a state-only scope and no way to read "that much".
- **Enchantress – Unexpected Judge** ("While this character is being challenged, she gets +2 {S}") needs an in-progress-challenge condition usable in static conditions.
- **Fairy Godmother – Mystic Armorer** ("your characters gain 'When this character is banished in a challenge, return this card to your hand'") grants complete abilities, but granted ability instances are never scanned for triggers.
- **Grand Duke – Advisor to the King** ("Prince, Princess, King, or Queen characters get +1 {S}") needs an OR over classification filters; four same-named statics fail `DuplicateAbilityName`.
- **Bibbidi Bobbidi Boo** ("play a character with the same cost or less for free") needs a printed-cost ceiling relative to a bound card instead of a fixed number.

## What Changes

- Characteristic and rule modifiers record the **controller of the resolving effect** at creation (machine threads `context.controller`); the `players.active()` fallback disappears from `add_modifier` and `add_rule_modifier`, so player-relative durations anchor to the effect controller's turn regardless of whose turn the effect resolved during.
- `TriggerExpr::CharacterDamaged { card, victim }` and `TriggerExpr::DamageRemoved { card, player }` watch the recorded damage events with source-card and player scoping, mirroring the round-1 `ObjectReadied` pattern.
- The replacement pipeline derives **proposed-event facts** (kind, victim objects, amount) from the clause about to execute and threads them through `EvalScope`; a `Predicate::ProposedEvent` expresses "if a character of yours would be dealt damage" and `ValueExpr::ProposedEventAmount` reads "that much" inside the rewrite.
- `GameState` records the **in-progress challenge** (challenger, defender) from declaration to the challenge end step; `Predicate::InChallenge(ChallengeRole)` exposes it to static conditions.
- Granted complete abilities carry their **payload** on the ability instance, resolved from the granting card's definition at grant time; the trigger scan queues granted triggered abilities (bearer-anchored, surviving the banish batch like printed leaves-play triggers), and the grant dies with its duration anchor.
- `StaticTarget::AnyOf(Vec<CardQuery>)` ORs whole target queries so one named static covers "Prince, Princess, King, or Queen characters".
- `EffectPlayRestrictions.at_most_cost_of: Option<BindingId>` caps a candidate's printed cost at a bound card's printed cost; `PrintedCostFilter` keeps its serde shape.

Constraint honored throughout: `crates/lorcana-cli` constructs `CardQuery`, `PrintedCostFilter`, and `TriggeredAbility` literals, so none of those structs gain fields; new vocabulary lands as enum variants (`TriggerExpr`, `Predicate`, `ValueExpr`, `StaticTarget`) or on structs cli never constructs (`EffectPlayRestrictions`, state structs).

No card files change: the eight cards are encoded by the concurrent card batch.

## Capabilities

### Modified Capabilities

- `expression-language`: damage taken/removed triggers, proposed-event condition and value, challenge-participation condition, any-of static target, bound printed-cost play restriction.
- `effect-resolution`: replacement predicates see the proposed event; granted complete abilities trigger.
- `runtime-state`: modifier/rule-modifier controller capture; in-progress challenge state; granted ability payloads and expiry.

## Impact

- `crates/lorcana-core`: `state/game/effects.rs` (controller capture), `resolution/machine/effects.rs` (controller threading, proposed-event derivation, bound-cost check), `resolution/machine/replacements.rs` + `mod.rs` (proposal checkpoint), `resolution/machine/triggers.rs` + `matching.rs` (damage triggers, granted triggers), `state/eval/{mod,query}.rs` (scope, predicates, values), `state/eval/characteristics.rs` (any-of target, challenge condition), `expression/{values,ability,effects}.rs` (new vocabulary), `state/{game/mod,game/objects,modifier}.rs` (challenge state, ability payloads), `turn/machine/actions.rs` (challenge window).
- `crates/lorcana-cards`: semantic validation for the new trigger/predicate/target vocabulary.
- Docs: `expression-semantics.md`, `card-schema.md`, `engine-model.md`.
- Untouched: `cards/**`, `crates/lorcana-cards/tests/**`, `crates/lorcana-cli/**`, printings.
