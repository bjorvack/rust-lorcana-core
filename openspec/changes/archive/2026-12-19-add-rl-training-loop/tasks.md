# Tasks

## 1. Spike: burn fit + backend decision

- [x] 1.1 Evaluate `burn-train`'s `rl` feature and `burn-rl` 0.22.1 traits against the PPO requirements (on-policy, GAE, clipped objective, entropy); record the use-vs-hand-roll decision and the pinned burn versions in `docs/ai-arena.md`.
- [x] 1.2 Micro-benchmark on the MacBook: toy policy net inference latency + PPO update step on CPU vs Metal; record the per-role device decision in `docs/ai-arena.md`.

## 2. `lorcana-encoding`

- [x] 2.1 Implement the vocabulary CLI command: registry walk → `fixtures/vocab/card-vocab.ron` (+ JSON twin), unknown buckets, canonical SHA-256; commit the generated Set-1 vocabulary.
- [x] 2.2 Implement decision-record encoding: redacted `GameView` → state tensors, `LegalAction` → action tensors, chosen index; feature-schema version constant.
- [x] 2.3 Wasm-cleanliness gate: the crate compiles to `wasm32-unknown-unknown` with serde-only dependencies.
- [x] 2.4 Tests: encoding determinism (same record → identical tensors), vocabulary hash verification, unknown-type bucketing (synthetic unknown keyword/effect), vocab-version mismatch refusal.

## 3. `lorcana-nn`

- [x] 3.1 Implement the models: card encoder over vocabulary features, state encoder, action encoder, masked-softmax policy head, value head, auxiliary heads (lore delta, game-end reason).
- [x] 3.2 Implement the artifact contract: `burn-store` save/load with metadata binding vocab hash + feature-schema version; loud refusal on mismatch.
- [x] 3.3 Tests: forward passes shape-check under varying enumeration sizes; artifact round-trip; mismatched vocab hash refuses to load; masked softmax sums to one over any enumeration.

## 4. `Environment` adapter

- [x] 4.1 Implement burn-rl's `Environment` over `lorcana-arena`: step = apply one enumerated action, observation = encoded view, action mask = enumeration, reward = terminal ±1, episode = setup to `GameResult`.
- [x] 4.2 Tests: adapter episodes agree with `lorcana_arena::run` on seed, result, and step count; the step budget aborts loudly; mulligan and choice decisions flow through the same interface.

## 5. PPO training loop

- [x] 5.1 Implement the loop: parallel self-play workers on the current policy → `TransitionBuffer` → GAE → clipped PPO updates with entropy bonus and gradient clipping → checkpoint (model + optimizer + seeds + cursor).
- [x] 5.2 Implement resume + weight sync: a run restarts from its checkpoint; workers reload the latest policy on the sync cadence; telemetry shards continue recording during training.
- [x] 5.3 Tests: checkpoint/resume reproduces the run trajectory; weight sync changes worker behavior and is deterministic per seed; buffer batching is shape-correct under variable action counts.
- [x] 5.4 KL early-stop guardrail: `PpoConfig::target_kl` (default `Some(0.05)`) aborts the remaining minibatches of the epoch and the remaining epochs once the per-minibatch KL estimate exceeds it; `UpdateMetrics.minibatches` records the applied count. Tests cover the abort and the unbounded path.
- [x] 5.5 Exploration levers: best-checkpoint retention (a `<out>/best/` checkpoint + `best.json` report promoted on vs-heuristic improvement, ties broken by vs-random, restored on resume) and the snapshot opponent pool (per-episode `snapshot_probability` draw from `opponent_pool` seats the non-learner seat, only learner-seat transitions enter the buffer, an empty/malformed pool degrades to mirror with one warning); runner flags `--opponents-dir` (default `<out>/best`) and `--snapshot-prob` (default 0.25). The ε-uniform rollout mix (lever 3) is deferred — see the dated design note.

## 6. Eval harness + gates

- [x] 6.1 Implement the fixed-corpus eval harness: mirrored-seat win rates vs `RandomAgent` and `HeuristicAgent` from a checkpoint, G0–G2 gates enforced, report JSON.
- [x] 6.2 Run the first overnight training batch from the random baseline; record the gate results in `docs/ai-arena.md`. (2026-12-18: completed — 1,500 iterations / ~17,000 episodes in the 600-min cap; full gate table in `docs/ai-arena.md`.)
  - Note (2026-12-17): NOT launched, per plan. The time-boxed smoke run
    (`cargo run --release -p lorcana-nn --example smoke-train`, 89 s,
    10 iterations × 12 episodes) is recorded in `docs/ai-arena.md` as
    end-to-end evidence: G0 passes from the first update, G1 (≥90% vs
    random) passes and holds, G2 at 37.5% and climbing. The real batch
    awaits launch.
- [x] 6.3 Assess G2; if it stalls, decide with data whether the opponent-hand auxiliary head enters scope (design D10) and record the outcome. (2026-12-18 verdict: G2 achieved — peak 89% vs heuristic, 71–89% band sustained; one instability episode at ~iter 1500 (entropy spike to 1.26, collapse to 37%, recovered to 69%) documented with stabilization follow-ups; opponent-hand head not indicated — the dips were pool-adaptation variance, not information poverty.)
  - Note (2026-12-17): preliminary read from the smoke curves — G2 looks
    reachable without the opponent-hand head: the vs-heuristic win rate
    climbs monotonically (0% → 25% → 37.5% over 10 iterations), entropy
    declines healthily, and KL stays bounded; the blocker is training
    volume (120 episodes so far), not information poverty. The corpus is
    small (8 games per row, ±17 points), so the overnight batch decides.

## 7. Documentation + final gates

- [x] 7.1 Update `docs/ai-arena.md`: backend decision, architecture delta (encoding/models/loop), gate record, run profile; `docs/index.md` reading order.
- [x] 7.2 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
