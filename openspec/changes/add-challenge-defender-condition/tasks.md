# Tasks

## 1. Confirm

- [x] 1.1 Re-verify the probe with machine tests using only existing
  vocabulary; discard this change if the surface already expresses the
  capability.
  - Re-verified 2026-12-29 at e720a05
    (`state::eval::tests::challenge_defender_probe`, three passing pins):
    `Duration::While(InChallenge(Challenger))` on an effect-created modifier
    is a silent no-op even mid-challenge (the predicate reads the absent
    evaluation source); a While modifier whose condition stops holding is
    pruned by the expiry pass, so a While duration cannot span the gaps
    between challenge windows; the surviving unconditional `ThisTurn` shape
    widens the bonus to character defenders. Additional finding:
    `While(ControllerIsActive)` is trivially true for sourceless modifiers
    because the liveness scope falls back to the active player as
    controller.

## 2. Vocabulary

- [x] 2.1 Add `Predicate::InChallengeWith { role, other }` with CR 4.6.4-4.6.7
  and CR 4.6.8 doc references: the evaluated object holds `role` in the
  challenge in progress and the opposite participant matches `other`.

## 3. Evaluation wiring

- [x] 3.1 Implement the predicate in the state evaluator: subject from the
  evaluation target (typed error when absent), false without an in-progress
  challenge, opposite-participant match through the ordinary per-card query
  matcher with play-zone vacuity.

## 4. Validation and encoding surface

- [x] 4.1 Semantic validation walks the `other` query; confirm no card-data
  or vocab-fixture change (the predicate has no card user yet).
  - The workspace compiles with no other exhaustive `Predicate` match needing
    an arm; the vocab fixture is derived from the card registry, which this
    change does not touch, so `vocab --check` stays green by construction.
  - Validation test: a dangling binding inside the participant query is
    rejected at authoring time
    (`semantic::tests::a_challenge_defender_query_with_an_unknown_binding_is_rejected`).

## 5. Tests and gate

- [x] 5.1 Predicate tests per spec scenario in `state/eval/tests.rs`, keeping
  the probe pins as gap documentation.
- [x] 5.2 End-to-end turn-machine scenarios in
  `tests/turn_actions/challenge.rs`: an Olympus-shaped action, challenge
  against a location (bonus applies in the damage step), challenge against a
  character (no bonus), and expiry at the turn boundary.
- [x] 5.3 `scripts/docker-run.sh ./scripts/check.sh` green; docs updated in
  the same change (`expression-semantics.md`, `engine-model.md`).
