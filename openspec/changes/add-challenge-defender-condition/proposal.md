# Proposal

## Why

Set 3's action Olympus Would Be That Way reads "Your characters get +3 {S}
while challenging a location this turn." The engine has no way to condition a
strength modifier on the defender's kind. The committed "while challenging"
vocabulary is `Predicate::InChallenge(ChallengeRole)`, which only pins the
evaluating *source* object's role and carries no query for the opposite
participant; effect-created modifiers — the carrier an action's
`ApplyModifier` leaves behind — have no source effect at all, so the
predicate cannot even name their carrier.

Probe (re-verified 2026-12-29 at e720a05, machine tests in
`crates/lorcana-core/src/state/eval/tests.rs`, module
`challenge_defender_tests`, tests named `probe_*`):

- `Duration::While(InChallenge(Challenger))` on an effect-created modifier
  never applies, even mid-challenge with the modifier's own carrier as the
  challenger: the predicate reads `EvalScope::source`, which effect-created
  modifiers do not have (`crates/lorcana-core/src/state/eval/liveness.rs`
  builds the condition scope from the modifier's source effect; the
  resolution machine passes `None`,
  `crates/lorcana-core/src/resolution/machine/effects.rs`).
- A `Duration::While` modifier is expired — and pruned by the expiry pass —
  whenever its condition is false at a checkpoint (CR 6.1.13), so a While
  duration cannot carry a challenge condition across the gaps between
  challenge windows: "this turn" needs a lifetime separate from the
  application condition.
- The only effect-created shape that survives the checkpoint is an
  unconditional duration (`Duration::ThisTurn`), which cannot constrain the
  defender's kind: the bonus silently widens to challenges against
  characters.
- `ProposedEventChallenge { role, other }` names the exact relation but is
  replacement-only, and `TriggeredCard` reads the challenger, not the
  defender; neither gates a continuous strength read.

## What Changes

- Typed `Predicate::InChallengeWith { role, other }`: the *evaluated object*
  — the modifier carrier, static candidate, or explicit evaluation target —
  holds `role` in the challenge currently in progress (CR 4.6.4-4.6.7) and
  the opposite participant matches `other`'s card query, covering the CR
  4.6.8 location-defender case. The subject is the evaluation target, not
  the expression source, so effect-created modifiers resolve per modified
  object. Without an in-progress challenge it does not hold; without an
  evaluated object it fails loudly.
- The consumer shape is the existing continuous-modifier machinery:
  `ApplyModifier` with a `ValueTiming::Current` `ValueExpr::Conditional`
  amount and `Duration::ThisTurn` separates "applies only while" from
  "lasts this turn" without new modifier state. No `Modifier` struct,
  liveness, or expiry change.
- Semantic validation walks the predicate's query like the other
  participant-query predicates; an evaluation position without a subject
  object fails loudly at evaluation with a typed error.

## Capabilities

### Modified Capabilities

- expression-language: a challenge-participation predicate that constrains
  both participants' kinds and reads the evaluated object as its subject.

## Impact

- `crates/lorcana-core/src/expression/values.rs` — the
  `Predicate::InChallengeWith` variant with CR references.
- `crates/lorcana-core/src/state/eval/query.rs` — the predicate arm and its
  subject/opponent matching helper.
- `crates/lorcana-cards/src/semantic.rs` — validation walks the `other`
  query.
- `crates/lorcana-core/src/state/eval/tests.rs` — predicate tests and the
  probe pins (kept as gap documentation).
- `crates/lorcana-core/tests/turn_actions/challenge.rs` — end-to-end
  scenarios: an Olympus-shaped action, the turn machine's challenge against
  a location and against a character, and the turn boundary.
- `docs/expression-semantics.md`, `docs/engine-model.md` — predicate
  semantics and the lifetime/application-condition split.
- Out of scope: encoding Olympus Would Be That Way itself (follows in an
  `encode-set3-*` batch); card data and vocab fixtures are untouched — the
  new predicate has no card user yet.
