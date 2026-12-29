# Tasks

## 1. Eval memory retention

- [ ] 1.1 Find and fix the per-eval-game retention in the checkpoint evaluation path (watcher evidence: RSS 950 MB → 2.9–4.1 GB across evals, ~25 MB/game retained); per-game state must be released as each eval game completes. Add a regression test pinning the fix at the retaining container.

## 2. Argument parser

- [ ] 2.1 Fix `train.rs` boolean-flag parsing so `--no-anchors` (and any other flag taking no value) does not consume the following token; extend the existing `tests` module in the binary with the regression case.

## 3. Witness and gate

- [ ] 3.1 Bounded witness run on this host (`--max-minutes` small, checkpoint eval included) showing RSS stays bounded across the eval; paste the memory watcher's before/after evidence.
- [ ] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
