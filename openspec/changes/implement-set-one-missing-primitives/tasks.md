# Tasks

## 1. Trigger event predicates and references

- [x] 1.1 Add a failing regression test for “whenever you play a character/item/action” trigger matching and implement typed play-kind trigger predicates; verify trigger queuing and nonmatching plays in the test pass.
- [x] 1.2 Add a failing regression test for challenge-caused banishment triggers distinguishing challenge banishment from effect banishment, implement the typed predicate and event provenance matching, and verify both positive and negative cases pass.
- [x] 1.3 Update `docs/expression-semantics.md`, `docs/rules-map.md` if trigger-rule interpretation changes, and the generated primitive inventory; verify the documentation examples type-check or match generated typed samples.
- [x] 1.4 Add failing regression tests for play triggers filtered by printed name, classification, and printed-cost bounds, implement the typed filters and triggering-card references, and verify Stitch-style reduced-payment negative cases and Anna/name positive cases pass.
- [x] 1.5 Add a failing regression test for independent trigger clauses sharing one effect, implement the typed representation or encoding pattern, and verify John Silver-style play and quest triggers each fire independently.
- [x] 1.6 Add failing regression tests for defender-side “when this character is challenged” triggers and challenging-player references, implement challenge-declared participant precision, and verify Flynn/Mad Hatter positive cases plus “this character challenges” negative cases pass.
- [x] 1.7 Add failing regression tests for general banishment triggers filtered by source, owner, and effective keyword, implement the typed predicates and post-zone-change triggering-card references, and verify Gramma Tala, Musketeer Tabard, Dr. Facilier, Mickey Mouse – Wayward Sorcerer, and Marshmallow-shaped positive/negative cases pass.
- [x] 1.8 Update `docs/expression-semantics.md`, `docs/rules-map.md` where trigger interpretation changes, and the generated primitive inventory; verify documented examples type-check or match generated typed samples.

## 2. Static, rule, and legality modifiers

- [x] 2.1 Add failing regression tests for source-aware static targeting with two copies of the same card in play, implement typed source/self target resolution, and verify each copy modifies only itself.
- [x] 2.2 Add failing regression tests for conditional and count-derived static amounts recalculating when state changes, implement continuous static evaluation, and verify immediate recalculation without a manual refresh event.
- [x] 2.3 Add failing regression tests for typed `CanQuest`, `CanChallenge`, and `CanReady` prevention at the quest declaration, challenge declaration, and ready-step seams, implement rule-modifier representation and enforcement, and verify prevention supersedes permission under CR 1.2.2.
- [x] 2.4 Add failing regression tests for relational challenge limiters evaluated against the declared challenger/target pair, implement the typed relation and challenge-legality integration, and verify Captain Hook/Gantu-shaped protected-target, unprotected-target, printed-cost, and source-leaves-play cases pass.
- [x] 2.5 Add failing regression tests for additional normal-inking permission, implement typed allowance tracking separate from direct inkwell insertion, and verify Belle-shaped one-extra-ink, no-reset-after-replay, and duplicate-copy cases pass.
- [x] 2.6 Add failing regression tests distinguishing applied modifiers captured at resolution from continuous statics evaluated for later-entering objects, implement explicit application semantics, and verify Mulan-shaped later-entry exclusion and continuous-rule later-entry inclusion pass.
- [x] 2.7 Implement remaining static abilities that modify characteristics, grant or remove keywords or abilities, and affect legality where Set 1 requires them; verify representative positive, negative, duplicate-copy, and source-leaves-play tests pass.
- [x] 2.8 Update `docs/design-overview.md`, `docs/expression-semantics.md`, and primitive inventory documentation for static, rule, relational, and additional-ink evaluation; verify `./scripts/check.sh` passes after the group.

## 3. Generated ongoing operations and durations

- [x] 3.1 Add failing regression tests for generated-effect identity surviving source-object removal, implement the generated-operation state representation and lifetime cleanup rules, and verify deterministic snapshots and event provenance pass.
- [x] 3.2 Add failing regression tests for floating and delayed triggers resolving after their source leaves play, implement creation, preservation, matching, expiry, and resolution-condition evaluation, and verify end-of-turn and repeated Steal from the Rich-shaped floating-trigger cases pass.
- [x] 3.3 Add failing regression tests for object-aware and consumption-aware duration expiry at checkpoints, implement expiry before game-state checks, and verify modifiers stop applying exactly at the configured boundary.
- [x] 3.4 Add failing regression tests for controller-aware “during their next turn” durations, implement typed affected-controller tracking or derivation, and verify current-turn inactivity, next-turn activity, and expiry for opposing targets pass.
- [x] 3.5 Add failing regression tests for generated keyword grants with controller-aware durations, implement the grant representation and integration with keyword behavior, and verify Iago/John Silver/The Beast is Mine-shaped Reckless quest prevention, challenge pressure, and expiry pass.
- [x] 3.6 Update `docs/engine-model.md` and `docs/expression-semantics.md` with generated-operation lifetime, applied/continuous, and controller-aware duration semantics; verify the documented ordering is covered by tests.

## 4. Payment modifiers and effect-initiated plays

- [x] 4.1 Add failing regression tests for runtime-created cost reductions applying to matching plays, not applying to nonmatching plays, being consumed by free plays, and expiring at duration boundaries; implement the payment integration and verify all cases pass.
- [x] 4.2 Add failing regression tests for continuous static payment modifiers and conditional self-referential payment modifiers, implement quotation-time evaluation without rewriting printed cost, and verify Mickey Mouse – Wayward Sorcerer-shaped continuous and LeFou-shaped self-referential cases pass.
- [x] 4.3 Add failing regression tests for effect-initiated plays with normal payment and free play, implement the typed nested play path through existing turn-action/payment/stack machinery, and verify payment provenance, trigger timing, prevention interaction, and no-partial-state rollback pass.
- [x] 4.4 Implement effect play restrictions for card kind, classification, printed-cost bound, and zone source as typed data; verify Genie/Just in Time-shaped legal and illegal candidate tests pass without card-ID branches.
- [x] 4.5 Update `docs/costs-and-payments.md` and `docs/engine-model.md` for effect play and generated/static/self-referential payment modifiers; verify `./scripts/check.sh` passes after the group.
- [ ] 4.6 Fix effect-initiated plays resolving from a bag-ability trigger: the accepted optional free play (genie-powers-unleashed quest trigger) executes no clauses and records no events at catalog level, while the same `PlayCards` shape works from a turn-action card resolution. Add an engine-level regression test for a `PlayCards` clause inside a triggered ability's effect, fix the continuation flush, and restore the catalog-level accepted-free-play behavior test.

## 5. Queries, movement, reveal, and visibility

- [x] 5.1 Add failing regression tests for printed-cost-bounded card queries, implement typed cost comparisons in query evaluation, and verify boundary values, nonmatching candidates, and payment-independence cases pass.
- [x] 5.2 Add failing regression tests for moving cards into the inkwell facedown and exerted, implement explicit movement state, and verify moved ink cannot pay until legally readied while remaining hidden even from its owner.
- [x] 5.3 Add failing regression tests for owner-relative movement and shuffling into the affected card owner's deck, implement typed destination-owner resolution, and verify Magic Broom-shaped controller/owner distinction and deterministic shuffle provenance pass.
- [x] 5.4 Add failing regression tests for reveal-aware selection and movement, implement reveal provenance and public/private view behavior, and verify hidden looks do not become public while explicit reveals do.
- [x] 5.5 Update `docs/expression-semantics.md`, `docs/engine-model.md`, and primitive inventory documentation; verify visibility and deterministic replay tests pass.

## 6. Remaining-blocker verification

- [x] 6.1 Re-audit every remaining unmatched Set 1 wording after groups 1-5, identify any concrete conditional-banishment or replacement-shaped behavior actually still blocked, and either add a narrowly scoped regression-backed task or document why no general replacement primitive is required.
- [x] 6.2 Re-run the Set 1 unmatched-text report and template selftests, update wording templates only for primitives implemented in this change, and verify generated draft snippets still parse through real typed definitions.
- [x] 6.3 Update the Set 1 coverage matrix notes for newly unblocked behavior families without marking cards `Encoded` before card-level behavior tests exist; verify the matrix remains mechanically consistent.
- [x] 6.4 Confirm Robin Hood – Unrivaled Archer is encoded in the Set 1 content workflow using existing primitives rather than treating it as blocked by this change.

## 7. Integration gate

- [x] 7.1 Add deterministic replay, rollback, and invariant coverage spanning generated operations, effect plays, continuous modifiers, visibility, and turn-boundary expiry; verify the new integration tests pass.
- [x] 7.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, resolve every failure, and verify both commands pass cleanly.
- [x] 7.3 Review the implemented primitive inventory against the delta specs and confirm every requirement has at least one linked regression test or document any remaining explicitly unsupported behavior as a loud failure.

## Workflow follow-up

- Return to `add-set-one-content` and use the implemented primitives to encode the newly unblocked card batches with behavior tests.
- Revisit completed implementation work only where the revised specs expose a semantic mismatch; completed tasks 1.1-2.2 remain valid because they cover play-kind triggers, challenge-banisher provenance, source-aware static targets, and continuous numeric evaluation, but their integration must be rechecked against the new trigger-filter, victim-reference, and applied/continuous distinctions.
- Archive this change only after review confirms the primitive requirements are complete.
