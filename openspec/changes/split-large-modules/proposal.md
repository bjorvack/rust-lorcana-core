# Proposal

## Why

A few files hold most of the engine (re-measured 2026-12-15): `resolution/machine.rs` 7,209 lines, `state/game.rs` 5,151, `state/planner.rs` 3,458, `state/eval.rs` 2,952, `turn/machine.rs` 1,902, plus `tests/turn_actions.rs` at 6,421. Reviews, navigation and merges suffer, and the file boundaries do not match the concepts in `docs/engine-model.md`.

## What Changes

- Split each large module into cohesive submodules along engine-model concepts, preserving public methods, types and signatures (re-exports) and behavior.
- Where a concept seam will not split by moving code, compose it: extract component structs, and compose `GameState`'s registries (id generators, events, modifiers, durations, player resources, payments) into owned components. Public field grouping may change; methods, types and signatures do not.
- Split `tests/turn_actions.rs` by turn action (ink, play, quest, challenge, shift, sing, triggers) with shared helpers in a support module.
- Define and enforce a soft file-size budget in review guidance, verified per commit with a `cargo-public-api` listing.

## Capabilities

### New Capabilities

### Modified Capabilities

## Impact

- `crates/lorcana-core/src/{resolution,state,turn}` and `crates/lorcana-core/tests`.
- `docs/rust-guidelines.md` (size budget, module layout), `docs/engine-model.md` (module map).
- `GameState`'s public fields may regroup into components (design decision 4); churn is confined to `lorcana-core` — `lorcana-cli` and `lorcana-cards` import no `state::` paths.
- Pure refactor of behavior, tracked in `.openspec.yaml` as `skip_specs`; run last to avoid conflicts with schema work.
