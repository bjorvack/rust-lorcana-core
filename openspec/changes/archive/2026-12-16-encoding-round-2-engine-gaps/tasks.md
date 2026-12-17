# Tasks

## 1. Modifier controller correctness (bug)

- [x] 1.1 Write the failing turn-machine regression test first: an opponent-turn Start-of-Turn trigger grants "+1 {S} until the start of your next turn" to its controller's character; the boost must expire at the start of the controller's next turn.
- [x] 1.2 Add `controller: PlayerId` to `add_modifier` and `add_rule_modifier`; drop the `players.active()` fallback; machine threads `context.controller`; update call sites.
- [x] 1.3 Add an opponent-turn trigger test asserting the granted duration resolves to the controller's next turn.

## 2. Damage taken trigger

- [x] 2.1 Add `TriggerExpr::CharacterDamaged { card, victim }`.
- [x] 2.2 Match `DamageDealt` events; victim owner scoping from the affected card's instance; source-card filter like ready triggers.
- [x] 2.3 Validate: reject iterated victim scopes and non-source card references.
- [x] 2.4 Turn-machine tests: opposing-character damage fires, own-character damage does not, source-scoped self-damage fires.

## 3. Damage removed trigger

- [x] 3.1 Add `TriggerExpr::DamageRemoved { card, player }`.
- [x] 3.2 Match `DamageRemoved` events; player scope via `trigger_player_matches` on the remover; source-card filter.
- [x] 3.3 Validate like the damage-taken trigger.
- [x] 3.4 Machine tests: "you remove" scoping fires for the remover and not the opponent; zero-amount removal records nothing.

## 4. Proposed-event replacement scope

- [x] 4.1 Add `ProposedEventFacts` and the `EvalScope.proposed_event` field with its builder.
- [x] 4.2 Derive facts from damage-shaped clauses at the proposal checkpoint; attach to the replacement-evaluation scope.
- [x] 4.3 Add `Predicate::ProposedEvent { kind, victim }` and `ValueExpr::ProposedEventAmount` with evaluation arms.
- [x] 4.4 Thread facts through the rewrite frame's `EffectContext` so the rewrite reads the proposed amount.
- [x] 4.5 Validate: `ProposedEvent` predicates are replacement-only.
- [x] 4.6 Tests: damage-dealt replacement redirects "that much" damage to the source; a non-matching victim does not apply; the rewritten node runs once.

## 5. Challenge participation condition

- [x] 5.1 Add `GameState.challenge: Option<ActiveChallenge>` with set/clear at the challenge declaration and end steps.
- [x] 5.2 Add `Predicate::InChallenge(ChallengeRole)` evaluated against the scope source.
- [x] 5.3 Tests: a defender-side static boost applies during challenge damage and not after; challenger side mirrors; no boost outside challenges.

## 6. Granted ability triggers

- [x] 6.1 Add `granted` payload and `grant_effect` anchor to `AbilityInstance`; resolve the granted body from the granting card's definition at grant time (loud error when undefined).
- [x] 6.2 Scan granted triggered payloads in the in-play trigger scan, skipping dead grants.
- [x] 6.3 Include granted payloads in the banished-watcher snapshot; sweep granted instances with their expired `grant_effect`.
- [x] 6.4 Tests: a granted banish-in-challenge trigger returns the bearer to hand; the grant expires with its duration; the granting card's own copy does not double-fire.

## 7. Any-of static target

- [x] 7.1 Add `StaticTarget::AnyOf(Vec<CardQuery>)` evaluated through `static_query_matches`.
- [x] 7.2 Validate: walk every sub-query's references; reject an empty `AnyOf`.
- [x] 7.3 Tests: a four-classification single static boosts each matching character and none of the others; one named ability, no duplicate names.

## 8. Bound printed-cost play restriction

- [x] 8.1 Add `EffectPlayRestrictions.at_most_cost_of: Option<BindingId>`; check the candidate's printed cost against the bound card's definition cost with loud errors on missing/multi-card bindings.
- [x] 8.2 Tests: a candidate at the bound cost plays, an expensive one is refused, and a missing binding fails loudly.

## 9. Docs and gates

- [x] 9.1 Update `docs/expression-semantics.md` (new triggers, predicate, value, static target, play restriction, proposed-event scope).
- [x] 9.2 Update `docs/card-schema.md` and `docs/engine-model.md` (challenge state, ability payloads, modifier controller note).
- [x] 9.3 `openspec validate --all --strict --no-interactive` passes.
- [x] 9.4 Scoped gates green: `cargo test -p lorcana-core`, `cargo clippy -p lorcana-core --all-targets -- -D warnings`, `cargo test -p lorcana-cards --lib`, `cargo clippy -p lorcana-cards --lib -- -D warnings`. No workspace-wide commands.
