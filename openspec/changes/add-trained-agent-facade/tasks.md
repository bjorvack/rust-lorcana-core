# Tasks

## 1. Weights and loading

- [x] 1.1 Promote the best checkpoint (`runs/day1/best/model.bpk` + its `checkpoint_identity` and evaluation summary) to a committed path in `crates/lorcana-nn`. Verify: a fresh checkout contains the model bytes and the manifest names the checkpoint identity.
- [x] 1.2 Add `artifact::load_from_bytes` using burn-store's in-memory reader, keeping the vocabulary-hash and feature-schema binding. Verify: loading the committed bytes reproduces the file-loaded driver's decisions on a fixed position; tampered bytes fail naming the binding.

## 2. The trained agent

- [x] 2.1 Add the owned `TrainedAgent` (name `trained`, argmax via `PolicyDriver`) implementing the arena agent trait, constructed from the committed vocabulary and the game's definitions. Verify: a native test drives a seeded episode with two trained agents to a result; repeated runs are identical.
- [x] 2.2 Add the facade surface: `set_agent_model(player, weights)` building and attaching the agent, and the `"trained"` arm in `set_agent` that fails loudly without weights. Verify: wasm and native parity tests drive a full trained-vs-trained episode through the facade and match the native driver.

## 3. Wasm gate and budget

- [ ] 3.1 Add `lorcana-nn` to `scripts/check-wasm.sh`. Verify: the gate passes with the crate included.
- [x] 3.2 Measure the client wasm bundle growth from the burn dependency and record it in `docs/ai-arena.md`; scope lorcana-nn's `metal` feature to non-wasm targets if the measurement demands it. Verify: the measurement is recorded with the build used.

## 4. Documentation and gates

- [x] 4.1 Document the trained seat agent in `docs/ai-arena.md` (weights path, promotion flow, the facade method) and note the consumer steps for `lorcana-web` (fetch the exported weights, call the new method at the next pin bump). Verify: the docs name the promotion flow end to end.
- [x] 4.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh` (plus `CHECK_WASM=1 ./scripts/check.sh`), and resolve all failures.
