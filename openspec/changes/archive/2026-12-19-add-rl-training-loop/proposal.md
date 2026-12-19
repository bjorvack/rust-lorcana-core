# Proposal

## Why

The foundation change (`add-ai-arena-foundation`, archived) delivered the
deterministic arena, telemetry shards, the agent boundary, and the
benchmark: 4.6 games/s measured, 330 decisions/s, node-parity wasm. The
models do not exist yet. This change builds Phase 2 — the play model and
its training loop — against that foundation, using the confirmed seams:
burn-rl's `Environment`/`Policy`/`TransitionBuffer` traits (verified
published, maintained by burn's author, seams match the arena exactly) and
burn 0.22.x for tensors and training.

The hardware constraint is one Apple Silicon MacBook. The backend matrix
is therefore Metal vs CPU only; the device decision is a first task with a
micro-benchmark, and the default is CPU-first (the arena is
enumeration-bound, not inference-bound: ~3 ms decision budget).

## What Changes

- **`lorcana-encoding`** (serde-only, wasm-clean): a generated card
  vocabulary from the registry (definition IDs, effect ops, trigger kinds,
  keywords, classifications — unknown-bucketed and content-hashed), and
  deterministic tensor encoding of telemetry decision records (redacted
  view, legal-action list, chosen index) for training and inference. One
  encoder, used by the trainer, the eval harness, and later the wasm
  client.
- **`lorcana-nn`** (burn): the card encoder over typed-AST features, a
  state encoder, and a policy/value stack whose policy head **scores the
  enumerated candidate actions** (variable action space: a state-action
  scoring head with masked softmax, never a fixed action softmax). Value
  and auxiliary heads (lore delta, game-end reason) share the state
  encoder. Artifacts are `burn-store` weights plus metadata binding the
  vocab hash and feature-schema version.
- **`Environment` adapter**: burn-rl's `Environment` trait implemented over
  `lorcana-arena` — one step = one enumerated action applied to the
  machine; observation = the redacted view encoding; action mask = the
  enumeration; reward = terminal win/loss ±1.
- **PPO training loop**: on-policy — burn-rl's `TransitionBuffer` fed by
  parallel self-play workers running the current policy; GAE, clipped
  objective, entropy bonus, gradient clipping; checkpoint/resume; periodic
  weight sync into workers. Telemetry shards continue to be written for
  offline analysis; the buffer, not the shards, feeds the optimizer.
- **Eval harness + gates**: fixed-seed win-rate evaluation against the
  random and heuristic reference agents, with staged gates (sanity →
  beats random → approaches heuristic) recorded in `docs/ai-arena.md`.
- **Out of scope, unchanged**: deck search and the win-rate surrogate, the
  league, Elo anchors, MCTS, set generalization. Each is a later change.

## Capabilities

### Added Capabilities

- `rl-encoding`: the vocabulary and tensor encoding contract.
- `rl-environment`: the burn-rl environment adapter over the arena.
- `rl-models`: the network stack and its versioned artifacts.
- `rl-training`: the PPO loop, checkpoints, and the staged evaluation gates.

## Impact

- **New crates**: `crates/lorcana-encoding` (serde-only, wasm-clean),
  `crates/lorcana-nn` (burn-based; the burn dependency is
  feature-gated behind `training`/`inference` features so the default
  `cargo check` profiles of the workspace stay cheap).
- **Modified crates**: `crates/lorcana-arena` (an `Environment` adapter
  module), root `Cargo.toml` (workspace members).
- **Docs**: `docs/ai-arena.md` gains the backend decision, training-gate
  record, and run profile; `docs/index.md` reading order.
- **New fixtures**: none (the vocabulary is generated into
  `fixtures/vocab/` by a CLI command and committed).
- **Untouched**: `cards/**`, engine internals, `lorcana-wasm` (the client
  consumes `lorcana-encoding` + `lorcana-nn` in a later change).
