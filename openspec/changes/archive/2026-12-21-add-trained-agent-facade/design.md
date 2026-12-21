# Design

## Context

`lorcana-nn` already contains everything the trained path needs except
exposure: `PolicyDriver::decide` is the inference entry (encode → forward →
argmax), `PolicyAgent` wraps it in the arena's agent trait (name `policy`),
and burn-store's artifact format embeds the vocabulary-hash and schema
bindings that keep a model and its inputs honest. The empirical wasm32 check
passes; the Flex backend is the wasm-verified inference path and the one
lorcana-nn's CPU evaluation already uses.

## Decisions

### D1 — Weights are committed, the checkpoint identity pins them

Promote `runs/day1/best/model.bpk` (556 KB) to a committed path (e.g.
`crates/lorcana-nn/assets/trained/model.bpk`) beside a manifest recording the
checkpoint identity and evaluation summary. `runs/` stays ignored; training
continues to write there, and promoting a new best is an explicit commit.

- *Why committed*: the web client must fetch a pinned, reproducible model
  the same way it consumes the engine pin; a release-URL indirection adds
  auth and caching questions for one 556 KB file.
- *Why not the optimizer state*: training-only (1.1 MB), never loaded at
  inference.

### D2 — Bytes-based artifact loading beside the file-based one

`artifact::load_from_bytes(bytes, ...)` mirrors `artifact::load`, using
burn-store's in-memory reader instead of `std::fs`. The metadata binding
(vocabulary hash, feature schema, vocab schema) is unchanged, so a mismatched
model fails loudly with the same diagnostics.

### D3 — An owned `TrainedAgent` for the facade

`TrainedAgent { driver: PolicyDriver, encoder: Encoder }` implements the
arena agent trait with name `trained` and deterministic argmax — the same
decision path as `PolicyAgent`, minus the borrows. Construction follows the
trainer's shape: vocabulary (embedded via `include_str!` of the committed
fixture) → `Encoder` → `CardTable` → artifact load → `PolicyDriver`. The
facade already holds the definitions and builds `Knowledge`.

### D4 — The client delivers the weights

The facade grows `set_agent_model(player: u64, weights: &[u8])`: it stores
the bytes, builds the `TrainedAgent`, and attaches it to the seat — one
method, no partial states. `set_agent(player, "trained")` without prior
weights fails loudly, naming the missing model. The client fetches the
exported `.bpk` (its sync pipeline copies the committed weights into
`public/models/`) and hands the bytes over.

### D5 — Wasm gate scope and bundle budget

`lorcana-nn` joins `scripts/check-wasm.sh` (it passes today; the gate keeps
it true). The burn dependency grows the client bundle — measure the wasm
output before and after; if the growth is unacceptable, scope lorcana-nn's
`metal` feature to non-wasm targets (the compile is unaffected either way)
and record the measured size in `docs/ai-arena.md`.

## Risks / Trade-offs

- [Bundle size from burn] → measured before merging (D5); the model itself
  is 556 KB and the Flex backend is pure Rust.
- [Model/encoding mismatch in the browser] → the artifact metadata binding
  (vocabulary hash, feature schema) fails the load loudly before any
  decision is made.
- [Trained-agent quality] → the promoted checkpoint's evaluation summary
  ships beside it (vs-heuristic 89 %, vs-random 100 % at promotion time);
  the agent is an option, not a replacement for the heuristic.

## Migration Plan

Engine-only until the client opts in: weights + loader + agent + facade land
together, the wasm gate covers the crate, and the client (its sync copies the
weights, its seat select gains the option, its contract flips) consumes it at
the next pin bump.

## Open Questions

- Whether the client should expose both agents side by side in the seat
  select or a single "AI" choice with a strength pick (client-side polish;
  does not affect this change's contract).
