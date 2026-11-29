# Tasks

## 1. Trigger event predicates

- [x] 1.1 Add a failing regression test for “whenever you play a character/item/action” trigger matching and implement typed play-kind trigger predicates; verify trigger queuing and nonmatching plays in the test pass.
- [x] 1.2 Add a failing regression test for challenge-caused banishment triggers distinguishing challenge banishment from effect banishment, implement the typed predicate and event provenance matching, and verify both positive and negative cases pass.
- [x] 1.3 Update `docs/expression-semantics.md`, `docs/rules-map.md` if trigger-rule interpretation changes, and the generated primitive inventory; verify the documentation examples type-check or match generated typed samples.

## 2. Static and continuous modifiers

- [x] 2.1 Add failing regression tests for source-aware static targeting with two copies of the same card in play, implement typed source/self target resolution, and verify each copy modifies only itself.
- [x] 2.2 Add failing regression tests for conditional and count-derived static amounts recalculating when state changes, implement continuous static evaluation, and verify immediate recalculation without a manual refresh event.
- [ ] 2.3 Implement static abilities that modify characteristics, grant or remove keywords or abilities, and affect legality where Set 1 requires them; verify representative positive, negative, duplicate-copy, and source-leaves-play tests pass.
- [ ] 2.4 Update `docs/design-overview.md`, `docs/expression-semantics.md`, and primitive inventory documentation for static evaluation; verify `./scripts/check.sh` passes after the group.

## 3. Generated ongoing operations

- [ ] 3.1 Add failing regression tests for generated-effect identity surviving source-object removal, implement the generated-operation state representation and lifetime cleanup rules, and verify deterministic snapshots and event provenance pass.
- [ ] 3.2 Add failing regression tests for floating and delayed triggers resolving after their source leaves play, implement creation, preservation, matching, expiry, and resolution-condition evaluation, and verify end-of-turn and next-turn cases pass.
- [ ] 3.3 Add failing regression tests for object-aware and consumption-aware duration expiry at checkpoints, implement expiry before game-state checks, and verify modifiers stop applying exactly at the configured boundary.
- [ ] 3.4 Update `docs/engine-model.md` and `docs/expression-semantics.md` with generated-operation lifetime semantics; verify the documented ordering is covered by tests.

## 4. Payment modifiers and effect-initiated plays

- [ ] 4.1 Add failing regression tests for runtime-created cost reductions applying to matching plays, not applying to nonmatching plays, being consumed by free plays, and expiring at duration boundaries; implement the payment integration and verify all cases pass.
- [ ] 4.2 Add failing regression tests for effect-initiated plays with normal payment and free play, implement the typed nested play path through existing turn-action/payment/stack machinery, and verify payment provenance, trigger timing, and no-partial-state rollback pass.
- [ ] 4.3 Implement effect play restrictions for card kind, classification, cost bound, and zone source as typed data; verify legal and illegal candidate tests pass without card-ID branches.
- [ ] 4.4 Update `docs/costs-and-payments.md` and `docs/engine-model.md` for effect play and generated payment modifiers; verify `./scripts/check.sh` passes after the group.

## 5. Queries, movement, reveal, and visibility

- [ ] 5.1 Add failing regression tests for cost-bounded card queries, implement typed cost comparisons in query evaluation, and verify boundary values and nonmatching candidates pass.
- [ ] 5.2 Add failing regression tests for moving cards into the inkwell facedown and exerted, implement explicit movement state, and verify the moved ink cannot pay until legally readied.
- [ ] 5.3 Add failing regression tests for reveal-aware selection and movement, implement reveal provenance and public/private view behavior, and verify hidden looks do not become public while explicit reveals do.
- [ ] 5.4 Update `docs/expression-semantics.md`, `docs/engine-model.md`, and primitive inventory documentation; verify visibility and deterministic replay tests pass.

## 6. Conditional banishment and remaining blockers

- [ ] 6.1 Add failing regression tests for conditional banishment and any Set 1 replacement-shaped behavior still blocked, implement the missing general expression/runtime primitive, and verify positive, negative, and unsupported-failure cases pass.
- [ ] 6.2 Re-run the Set 1 unmatched-text report and template selftests, update wording templates only for primitives implemented in this change, and verify generated draft snippets still parse through real typed definitions.
- [ ] 6.3 Update the Set 1 coverage matrix notes for newly unblocked behavior families without marking cards `Encoded` before card-level behavior tests exist; verify the matrix remains mechanically consistent.

## 7. Integration gate

- [ ] 7.1 Add deterministic replay, rollback, and invariant coverage spanning generated operations, effect plays, continuous modifiers, visibility, and turn-boundary expiry; verify the new integration tests pass.
- [ ] 7.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, resolve every failure, and verify both commands pass cleanly.
- [ ] 7.3 Review the implemented primitive inventory against the delta specs and confirm every requirement has at least one linked regression test or document any remaining explicitly unsupported behavior as a loud failure.

## Workflow follow-up

- Return to `add-set-one-content` and use the implemented primitives to encode the newly unblocked card batches with behavior tests.
- Archive this change only after review confirms the primitive requirements are complete.
