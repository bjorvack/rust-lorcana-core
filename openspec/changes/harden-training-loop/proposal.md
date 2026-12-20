# Proposal

## Why

The first full training batch (documented in `docs/ai-arena.md`, gate record 2026-12-18) achieved its gates — peak 89% vs heuristic, best checkpoint preserved — but exposed three weaknesses that would make longer or multi-machine runs untrustworthy:

1. **Promotion is a single-eval gamble.** The best-checkpoint promotion fired on one 200-game evaluation; the 89% peak was real, but a noisy 86% could have promoted a worse policy. The SPRT machinery (`lorcana-arena/src/rating.rs`) now exists and makes promotion decisions statistically sound.
2. **The instability episode had no early warning.** Entropy spiked 0.5 → 1.26 over a few iterations before the vs-heuristic collapse — a monitor watching the entropy band could halt the run loudly at the onset instead of after a multi-hour wander.
3. **Runner ergonomics for the fleet**: anchor evaluation now triples eval wall time (auto-loads committed anchors) with no opt-out; the resumed run's progress counter restarts at 0, misreporting position; and the weight-sync regression test flakes on Flex's per-process init draw.

The desktop node takes over training next (compute-fleet change); these fixes make its runs trustworthy before they start.

## What Changes

- **SPRT-gated promotion**: the trainer's promotion decision requires an SPRT H1 result — the paired evaluation outcomes since the incumbent (vs-heuristic win/loss sequence) are accumulated into `Sprt` (`lorcana-arena/src/rating.rs`) and a checkpoint is promoted only on H1 at the configured error rates. First eval always promotes (no incumbent).
- **Entropy-band halt**: `PpoConfig` gains `entropy_floor: Option<f32>` (default `Some(0.25)`); when the logged entropy falls below the floor, the trainer halts loudly with a diagnostic naming the iteration — the run stops *before* a collapse wanders, and resume-with-tuning is the recovery path.
- **Runner UX**: `--no-anchors` flag on the training runner (eval without the anchor corpus for fast cadence); the resumed run's progress counter continues from the cursor's iteration (display fix).
- **Weight-sync test hardening**: the flaky assertion is pinned against the init draw (seeded initializer or distribution-level assertion), per design note 15 of the training-loop change.

## Capabilities

### Modified Capabilities

- `rl-training`: SPRT-gated promotion, entropy-band halt, anchor-free evaluation option.

## Impact

- **Modified crates**: `crates/lorcana-nn` (trainer promotion logic, entropy monitor, eval-config flag, runner binary), `crates/lorcana-arena` (consumed read-only — `Sprt` already exists).
- **Untouched**: engine internals, `lorcana-wasm`, `lorcana-decksearch`, the `best/` retention semantics (lever 4 unchanged — SPRT gates *promotion*, retention still preserves any strictly-better eval as a floor).
