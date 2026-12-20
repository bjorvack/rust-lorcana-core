# Tasks

## 1. SPRT-gated promotion

- [ ] 1.1 Implement the promotion gate in `lorcana-nn/src/trainer.rs`: per promotion window, accumulate each checkpoint evaluation's vs-heuristic win/loss sequence into `lorcana_arena::rating::Sprt` (elo0 = 0 vs the incumbent's recorded rate, elo1 = +25, alpha = beta = 0.05, configurable); promote only on an H1 decision; first eval in a run always promotes; a decided H0 resets the accumulator.
- [ ] 1.2 Persist the accumulator's outcome sequence in the checkpoint (resume continues the window).
- [ ] 1.3 Tests: a decisively better challenger promotes within its eval; a flat/equal challenger never promotes across many evals (H0 at the bounds); the accumulator survives a resume round-trip; the first-eval-always-promotes rule holds.

## 2. Entropy-band halt

- [ ] 2.1 Implement `PpoConfig.entropy_floor: Option<f32>` (default `Some(0.25)`): the trainer halts loudly (iteration, entropy, resume hint) when a per-iteration entropy falls below the floor.
- [ ] 2.2 Tests: a normal run never trips the floor; a constructed sub-floor entropy halts with the diagnostic; the checkpoint is the pre-halt state.

## 3. Runner UX

- [ ] 3.1 Implement `--no-anchors` on the training runner: checkpoint evaluations skip the anchor corpus (faster cadence), default anchors-on.
- [ ] 3.2 Fix the resumed-run progress counter: seed the local counter from the cursor's iteration so logs and reports show the true position.
- [ ] 3.3 Tests: `--no-anchors` reports carry no anchor fields and run ~3× faster (cadence only, no timing assert — assert the anchor fields are absent); a resumed run's first progress print shows the cursor's iteration.

## 4. Weight-sync flake hardening

- [ ] 4.1 Pin the `weight_sync_changes_behavior_and_stays_deterministic_per_seed` test against the Flex init draw (explicit seeded initializer or loss-trajectory assertion) so it passes 10/10 consecutive runs.
- [ ] 4.2 Record the root cause in the test's doc comment (design D4 of this change; design note 15 of the training-loop change).

## 5. Gates

- [ ] 5.1 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh` (taskpolicy -b); both must pass — including 10 consecutive runs of the hardened weight-sync test.
