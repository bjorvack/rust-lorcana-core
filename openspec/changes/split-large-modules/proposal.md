# Proposal

## Why

A few files hold most of the engine: `resolution/machine.rs` 6,564 lines, `state/game.rs` 5,033, `state/planner.rs` 3,409, `state/eval.rs` 2,952, `turn/machine.rs` 1,772, plus `tests/turn_actions.rs` at 5,788 lines. Reviews, navigation and merges suffer, and the file boundaries do not match the concepts in `docs/engine-model.md`.

## What Changes

- Split each large module into cohesive submodules along engine-model concepts, preserving the public API (re-exports) and behavior.
- Split `tests/turn_actions.rs` by turn action (ink, play, quest, challenge, shift, sing, triggers) with shared helpers in a support module.
- Define and enforce a soft file-size budget in review guidance.

## Capabilities

### New Capabilities

### Modified Capabilities

## Impact

- `crates/lorcana-core/src/{resolution,state,turn}` and `crates/lorcana-core/tests`.
- `docs/rust-guidelines.md` (size budget, module layout), `docs/engine-model.md` (module map).
- Pure refactor, tracked in `.openspec.yaml` as `skip_specs`; no behavior contract changes. Run last to avoid conflicts with schema work.
