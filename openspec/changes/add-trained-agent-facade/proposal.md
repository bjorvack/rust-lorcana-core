# Proposal

## Why

The web client's seat configuration offers the engine's heuristic agent; the
engine also trains a play-policy model (`lorcana-nn`, PPO over burn) whose
trained policy already implements the arena's agent trait — but it cannot be
reached from the wasm facade: the facade's agent match hardcodes `random` and
`heuristic`, lorcana-nn is not a wasm dependency, the trained weights are
gitignored, and lorcana-nn's artifact loader is file-based (unusable in a
browser).

An empirical check (`cargo check -p lorcana-nn --target wasm32-unknown-unknown`)
passes warning-free with the crate's current features — burn gates its
backends internally by target, and the Flex backend lorcana-nn already uses
for CPU inference is burn's wasm-verified backend. The inference weights are
556 KB plus the committed 16 KB vocabulary. Bringing the trained model to the
facade is therefore exposure work, not new machinery.

## What Changes

- Commit the trained inference weights: promote the best checkpoint
  (`runs/day1/best/model.bpk`, 556 KB) with its `checkpoint_identity` into a
  committed path so builds and clients can load a pinned model.
- Add a bytes-based artifact loader beside the file-based one, using
  burn-store's in-memory reader, keeping the existing vocab-hash and
  feature-schema binding.
- Add an owned `TrainedAgent` implementing the arena's agent trait (name
  `trained`, deterministic argmax like `PolicyAgent`), holding its driver and
  encoder so it satisfies the facade's `Box<dyn Agent>` storage.
- Extend the wasm facade: `set_agent(player, "trained")` and
  `set_agent_model(player, weights_bytes)` so the client delivers the weights
  it fetched; construction mirrors the trainer's (vocabulary → encoder →
  driver → artifact load).
- Add `lorcana-nn` to the wasm-cleanliness gate and measure the client
  bundle growth; scope the `metal` feature to non-wasm targets if the
  measurement demands it.

## Capabilities

### New Capabilities

### Modified Capabilities

- `engine-wasm`: the trained model is attachable as a seat agent, with the
  weights delivered by the client.
- `arena-agents`: the trained policy is a registered reference agent.

## Impact

- `crates/lorcana-nn` (bytes loader, owned agent struct, committed weights).
- `crates/lorcana-wasm` (the `trained` agent arm + the weights method).
- `scripts/check-wasm.sh` (gate scope) and the client bundle size.
- Consumers: `lorcana-web` fetches the exported weights and offers a trained
  AI seat; its contract gains the new method at the next pin bump.
