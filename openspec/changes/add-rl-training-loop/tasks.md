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

- [ ] 4.1 Implement burn-rl's `Environment` over `lorcana-arena`: step = apply one enumerated action, observation = encoded view, action mask = enumeration, reward = terminal ±1, episode = setup to `GameResult`.
- [ ] 4.2 Tests: adapter episodes agree with `lorcana_arena::run` on seed, result, and step count; the step budget aborts loudly; mulligan and choice decisions flow through the same interface.

## 5. PPO training loop

- [ ] 5.1 Implement the loop: parallel self-play workers on the current policy → `TransitionBuffer` → GAE → clipped PPO updates with entropy bonus and gradient clipping → checkpoint (model + optimizer + seeds + cursor).
- [ ] 5.2 Implement resume + weight sync: a run restarts from its checkpoint; workers reload the latest policy on the sync cadence; telemetry shards continue recording during training.
- [ ] 5.3 Tests: checkpoint/resume reproduces the run trajectory; weight sync changes worker behavior and is deterministic per seed; buffer batching is shape-correct under variable action counts.

## 6. Eval harness + gates

- [ ] 6.1 Implement the fixed-corpus eval harness: mirrored-seat win rates vs `RandomAgent` and `HeuristicAgent` from a checkpoint, G0–G2 gates enforced, report JSON.
- [ ] 6.2 Run the first overnight training batch from the random baseline; record the gate results in `docs/ai-arena.md`.
- [ ] 6.3 Assess G2; if it stalls, decide with data whether the opponent-hand auxiliary head enters scope (design D10) and record the outcome.

## 7. Documentation + final gates

- [ ] 7.1 Update `docs/ai-arena.md`: backend decision, architecture delta (encoding/models/loop), gate record, run profile; `docs/index.md` reading order.
- [ ] 7.2 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
