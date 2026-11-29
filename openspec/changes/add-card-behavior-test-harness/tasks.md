# Tasks

## 1. Scenario foundation

- [x] 1.1 Extract the existing Set 1 catalog loading, setup, mulligan, card-placement, and object-arrangement helpers into `crates/lorcana-cards/tests/support/` without changing behavior; verify `cargo test -p lorcana-cards --test set_one_behavior` passes with the same test coverage as before.
- [x] 1.2 Implement labeled scenario construction and explicit arrangement for players, zones, in-play objects, readiness, drying, damage, lore, inkwell contents, controller, and active player; verify reproducible-arrangement and invalid-arrangement tests pass and unknown cards fail loudly.
- [x] 1.3 Normalize or account for opening-hand/setup noise before behavior arrangement and establish a behavior-event watermark; verify arrangement events are excluded from behavior-event assertions in a focused test.
- [x] 1.4 Document the arrangement model in `docs/testing.md`; verify the documented example matches the implemented API and `./scripts/check.sh` passes after the group.

## 2. Strict choices and behavior drivers

- [ ] 2.1 Implement typed semantic choice scripts for optional answers, card/player/mode/cost-branch selections, ordering, replacement, and bag abilities, with label-to-candidate resolution; verify positive scripting and wrong-kind diagnostics in focused integration tests.
- [ ] 2.2 Implement the resolution pump that fails on unscripted pending choices, ambiguous matches, and unused scripted choices; verify each failure mode has a regression test.
- [ ] 2.3 Implement behavior drivers for card plays, activated abilities, quests, challenges, turn transitions, bag resolution, and static-state observation through public engine seams; verify representative positive and rejection paths pass without direct effect invocation.
- [ ] 2.4 Document choice scripting and driver boundaries, including the current deterministic-payment limitation, in `docs/testing.md`; verify `./scripts/check.sh` passes after the group.

## 3. Semantic assertions and evidence probes

- [ ] 3.1 Implement normalized assertions for zone contents, object readiness/drying/damage, player lore, inkwell state, effective characteristics, keywords, prevention outcomes, and active modifiers; verify assertions distinguish semantic differences while ignoring irrelevant internal identity noise.
- [ ] 3.2 Implement filtered event and provenance assertions using the behavior watermark; verify event kind, ordering, participants, cause, and payment/banishment provenance can be asserted without requiring full event-log equality.
- [x] 3.3 Implement illegal-action and acceptance assertions at ordinary command-validation seams; verify an illegal action leaves state unchanged and a legal action can be driven intentionally.
- [ ] 3.4 Document semantic assertions, why raw `GameState` equality is not the default, and when bespoke full assertions remain appropriate; verify `./scripts/check.sh` passes after the group.

## 4. Representative migration and integration

- [x] 4.1 Migrate one continuous numeric static behavior test and one static keyword/prevention behavior test to the harness; verify both retain their original positive, negative, duplicate/scope, and source-removal assertions.
- [x] 4.2 Migrate one triggered-ability behavior test requiring bag resolution and optional answers; verify the migrated test still proves trigger queuing, choice handling, final state, and relevant event evidence.
- [x] 4.3 Migrate one action-effect behavior test; verify play payment, final zones, draw count, and discard placement remain covered.
- [x] 4.4 Add harness selftests proving unsupported behavior does not pass vacuously and complex interactions can still use bespoke machine access; verify these tests fail loudly for the intended negative cases and pass for the bespoke escape hatch.
- [ ] 4.5 Review migrated tests for accidental weakening, update `docs/testing.md` with reuse-versus-bespoke coverage guidance, and verify `openspec validate --all --strict --no-interactive` plus `./scripts/check.sh` pass.

## Workflow follow-up

- Return to `add-set-one-content` and use the harness to cover behavior-family batches of the `Authored` cards.
- Archive this change only after review confirms the implemented harness satisfies the `card-behavior-testing` requirements.
