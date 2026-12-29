# Proposal

## Why

The 2026-12-29 promotion refresh attempt failed its G2 gate: best checkpoint
(iteration 100 of 576) reached 48% vs heuristic (needs ≥50%), and past
iteration ~300 the policy diverged rather than plateaued — entropy
0.55 → 1.694 (the 2026-12-18 episode peaked at 1.26), vs-heuristic 8–17%,
SPRT decided H0 twice. The fixed PPO config was tuned on the pre-Set-3
vocabulary; the catalog now seats 816 definitions in the action space.
`docs/ai-arena.md` also carries the 2026-12-18 record's queued
stabilization follow-ups (per-iteration KL target tuning beyond the
single-update guardrail, entropy monitoring beyond the floor).

## What Changes

- Retune the PPO configuration for the current action space (candidate
  levers with the divergence evidence in hand: entropy-bonus weight, KL
  update target, epochs, gradient clip; learning rate if configurable),
  recording the rationale in the change's design note.
- Expose the retuned knobs as `train.rs` CLI overrides so future runs can
  vary without recompiling; keep the entropy-floor halt.
- If the design adds an entropy-ceiling early warning, that is logged
  behavior only (no spec-visible SHALL change); if a design choice turns
  out to alter a spec contract instead, drop `skip_specs` and author the
  `rl-training` delta.

## Capabilities

None: hyperparameter values are configuration (the `rl-training` spec
binds the loop's shape — KL-bounded updates, entropy floor, staged gates —
not the numbers).

## Impact

- `crates/lorcana-nn/src/trainer.rs` (`PpoConfig`), `bin/train.rs`
  (flags), their tests.
- The promotion rerun itself is operator flow (`train-and-promote-model`),
  not this change.
