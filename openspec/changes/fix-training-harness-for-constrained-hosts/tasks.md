# Tasks

## 1. Eval memory retention

- [x] 1.1 Find and fix the per-eval-game retention in the checkpoint evaluation path (watcher evidence: RSS 950 MB → 2.9–4.1 GB across evals, ~25 MB/game retained); per-game state must be released as each eval game completes. Add a regression test pinning the fix at the retaining container.
  - The retention was the eval forward's per-decision rebuild of the whole card-table tensor (`PolicyAgent` hand-rolled its forward instead of reusing the driver's precomputed inputs) plus a whole-catalog `Vec` clone per game — main-arena churn that glibc never returned. Fixed in `eval.rs`; regression test `eval::tests::the_eval_agent_decides_through_the_driver` pins the shared inference path. Witness: training baseline 1,474 MB → 2,740 MB sustained after one eval (before) vs bounded ~2,650–2,720 MB with flat later evals (after); a thread-per-game variant was tested and rejected (worse peaks, 3,445 MB — glibc caches thread arenas).

## 2. Argument parser

- [x] 2.1 Fix `train.rs` boolean-flag parsing so `--no-anchors` (and any other flag taking no value) does not consume the following token; extend the existing `tests` module in the binary with the regression case.
  - Arms now return the value-token count; the loop tail always advances past the flag. Regression tests: `a_valueless_flag_never_swallows_the_following_token`, `a_valueless_flag_mid_list_keeps_every_later_flag`.

## 3. Witness and gate

- [x] 3.1 Bounded witness run on this host (`--max-minutes` small, checkpoint eval included) showing RSS stays bounded across the eval; paste the memory watcher's before/after evidence.
  - `runs/witness-before` (old binary) vs `runs/witness-after-oldcfg` (fixed binary, same config values); watcher logs at `/tmp/opencode/memwatch-witness-before.log` and `/tmp/opencode/memwatch-witness-after-oldcfg.log`; details in the session report.
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
  - Openspec validate 88/88, fmt, clippy `-D warnings`, card fmt, vocab check, rustdoc `-D warnings` all green. Workspace tests green except the two known-red `trained_agent` VocabHash failures, the same-family `lorcana-wasm` parity abort, and one ADDITIONAL pre-existing red: `lorcana-cli` `primitive_needs_name_existing_changes` (its failing inputs are committed unmodified `cards/` state and the change directory it names is absent at HEAD — proven independent of this change's diff; see the report's Unsure section).

