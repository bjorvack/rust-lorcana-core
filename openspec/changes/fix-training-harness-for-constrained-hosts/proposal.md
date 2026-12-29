# Proposal

## Why

The 2026-12-29 promotion refresh attempt (recorded in `docs/ai-arena.md`)
could not run the skill's single long training shape on this host: the run
was SIGKILLed three times at post-checkpoint evals. Watcher evidence shows
eval spiking RSS 950 MB → 2.9–4.1 GB, with ~25 MB retained per eval-game
(never returned to the OS), on a 7.5 GiB host already 2.5 GB into swap with
a ~0.9 GB ClamAV cycle. Separately, the training CLI's boolean flags
(`--no-anchors`) swallow the token that follows them — every operator run
that day had to order flags carefully to avoid silent misconfiguration.

## What Changes

- Release per-eval-game state in the checkpoint evaluation path so repeated
  evals run in bounded memory; a long single training run becomes viable on
  constrained hosts again.
- Fix the `train.rs` argument parser so boolean flags do not consume the
  following token; extend the existing argument-parser tests.

## Capabilities

None: training-infrastructure bug fixes; no behavior contract changes
(`skip_specs`).

## Impact

- `crates/lorcana-nn/src/eval.rs` (or the eval call path in `trainer.rs`)
  and `crates/lorcana-nn/src/bin/train.rs`; their tests.
- No catalog, engine, or artifact changes.
