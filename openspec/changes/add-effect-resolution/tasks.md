# Tasks

## 1. Continuation core

- [ ] 1.1 Implement explicit resolution steps for effect work, nested actions, payments, choices, bag barriers, game-state checkpoints, and duration checkpoints, and verify deep nested effects terminate deterministically.
- [ ] 1.2 Implement ordered clause execution that continues independent clauses after a no-effect or failed clause, and verify dependent clauses consume actual outcomes.
- [ ] 1.3 Add typed failure outcomes for unpayable costs, unavailable mandatory choices, declined options, and unsupported capabilities, and verify unsupported behavior fails loudly.

## 2. Choices and nested actions

- [ ] 2.1 Implement validated card, player, name, mode, cost-branch, bag-ability, ordering, and mulligan choices, and verify only legal options are offered and illegal submissions are rejected.
- [ ] 2.2 Implement nested-action timing with a parent-effect barrier, and verify a nested play waits for its parent and resolves before older bag triggers.

## 3. Game-state checks and bag

- [ ] 3.1 Implement checkpointed game-state-check fixpoints that apply all results, queue triggers without resolving them, and repeat until stable, and verify transient lethal damage does not banish early.
- [ ] 3.2 Implement per-player bag sets, active-player selection, full resolution, turn-order passing, and late trigger joining, and verify bag order matches official scenarios.
- [ ] 3.3 Add regression tests for trigger guards, resolution conditions, usage receipts, floating triggers, delayed triggers, and once-per-resolution behavior.

## 4. Durations and replacements

- [ ] 4.1 Implement typed duration expiry at official checkpoints, including end-of-turn ordering and expiry-trigger queueing.
- [ ] 4.2 Implement pre-event replacement application with self-replacement first, affected-player choice, one application per event, duplicate non-stacking, and partial replacement, and verify no post-event undo is used.
- [ ] 4.3 Add integration tests proving modified events produce correct history, triggers, and last-known information.

## 5. Determinism and quality gate

- [ ] 5.1 Add property or invariant tests for fixpoint termination, bag exhaustion, replay determinism, and rollback without partial events.
- [ ] 5.2 Update `docs/engine-model.md` and `docs/expression-semantics.md` only where implementation decisions refine them, and verify documented behavior matches tests.
- [ ] 5.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after resolution behavior is reviewed and implemented.
- Use the resolution machine as the prerequisite for turn actions and full card behavior.
