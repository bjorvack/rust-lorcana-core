# Tasks

## 1. Setup and turn structure

- [ ] 1.1 Implement deterministic setup and mulligan commands with ordered players, and verify seeded replay produces identical hand and deck state.
- [ ] 1.2 Implement start-of-turn ready, set, and draw ordering, and verify main-phase commands are unavailable until the phase is complete.
- [ ] 1.3 Implement end-of-turn trigger, expiry, expiry-trigger, and final-check ordering, and verify a representative duration expires correctly.

## 2. Ink, play, and activated abilities

- [ ] 2.1 Implement inking with legality, once-per-turn tracking, face-down movement, and atomic commit, and verify non-inkable or repeated attempts are rejected.
- [ ] 2.2 Implement the play-card process using complete payment options, atomic payment, enter-play application, and action resolution, and verify cost-produced context is available to effects.
- [ ] 2.3 Verify an action remains in the Play zone while resolving and is excluded from discard checks during its own resolution.
- [ ] 2.4 Implement activated-ability announcement, cost selection, payment, and effect resolution, and verify unpayable abilities are rejected without partial application.
- [ ] 2.5 Verify enter-play modifiers apply before an unmodified in-play state is observable and on-play triggers resolve afterward.

## 3. Quest and challenge

- [ ] 3.1 Implement quest declaration, limits, costs, exertion, lore gain, triggers, and bag resolution, and verify lore is gained before quest triggers resolve.
- [ ] 3.2 Implement challenge declaration, limits, costs, exertion, and declaration-trigger bag barrier, and verify declaration triggers resolve before damage.
- [ ] 3.3 Implement challenge damage calculation, simultaneous damage, post-damage game-state check, bag barrier, challenge completion, and after-challenge effects.
- [ ] 3.4 Add tests proving participant removal prevents damage and readying a challenger does not remove it.

## 4. Validation, rollback, and unsupported actions

- [ ] 4.1 Add action-local checkpoint and bag assertions to quest and challenge integration tests.
- [ ] 4.2 Verify complete action validation and rollback so rejected actions leave state, events, payment resources, and pending triggers unchanged.
- [ ] 4.3 Implement stable unsupported-action rejections for location play and character movement, and verify neither produces a silent no-op.

## 5. Documentation and quality gate

- [ ] 5.1 Update `docs/engine-model.md` if implementation decisions refine action processes, and verify documented state machines match tests.
- [ ] 5.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after core actions are reviewed and implemented.
- Add keyword behavior and Set 1 card content against these action processes.
