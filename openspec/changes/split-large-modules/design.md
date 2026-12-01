# Design

## Context

Splitting is mechanical but the files are densely cross-referenced (`game.rs` is used by eval, planner and both machines). The existing test suite (`turn_actions`, `resolution_invariants`, Set 1 behavior tests) is the safety net.

## Goals / Non-Goals

**Goals:**
- No file over about 1,500 lines of non-test code without a documented reason.
- Public API and behavior unchanged; tests pass without edits other than moves.

**Non-Goals:**
- Renaming public items, changing visibility beyond what splitting requires, or redesigning state ownership.

## Decisions

1. **One module per commit**, each moving code verbatim with `mod`/`pub use` re-exports, so each diff is a pure move. Order: `eval.rs`, `planner.rs`, `game.rs`, `resolution/machine.rs`, `turn/machine.rs`, then tests.
2. **Split by engine-model concept**, e.g. `game.rs` into zones/objects, players/lore, events/queue, triggers, game-state checks; `resolution/machine.rs` into step execution, choices, optional/modal, per-player iteration, replacement.
3. **Verify moves with a no-semantic-change gate**: public API listing (`cargo public-api` or rustdoc JSON diff) before and after, plus the full suite.
4. **Test split keeps one helper module** to avoid copy-pasted builders.

## Risks / Trade-offs

- Churn conflicts with any in-flight work; schedule after schema changes.
- Private items may need `pub(super)`; keep visibility minimal and reviewed.
