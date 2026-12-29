# Tasks

## 1. Design

- [x] 1.1 Design note (`design.md`): cite the 2026-12-29 divergence evidence and the 2026-12-18 stabilization follow-ups; name the concrete knob changes (old → new) and why each addresses either the 48%-ceiling or the entropy divergence; state what a validation pass looks like before the full promotion rerun.

## 2. Implement

- [x] 2.1 Apply the retuned `PpoConfig` defaults with the design's rationale in comments; keep the entropy-floor halt; extend `train.rs` with CLI overrides for the retuned knobs (value-taking flags only, parser bug fixed separately by `fix-training-harness-for-constrained-hosts`).
  - `entropy_bonus` 0.01→0.003, `target_kl` 0.05→0.03, `epochs` 2→3, `learning_rate` 3e-4→2.5e-4, `episodes_per_iteration` 8→16; new `entropy_ceiling: Some(1.0)` logged-only warning; floor halt kept at 0.25. Flags: `--entropy-bonus`, `--target-kl` (number|none), `--epochs`, `--learning-rate`, `--episodes`, `--entropy-ceiling` (number|none) via the typed `KnobOverride`.
- [x] 2.2 Unit tests pinning the new defaults and the new flags.
  - `trainer::tests::the_smoke_profile_carries_the_retuned_defaults`; train.rs flag tests `the_retuned_knobs_take_values_and_keep_defaults_when_absent`, `none_disables_the_optional_guards`, `an_optional_knob_rejects_non_numeric_non_none_values`.

## 3. Validate

- [x] 3.1 Bounded validation run on this host (use the harness fixes: small `--eval-games`, `--no-anchors`, bounded `--max-minutes` cycles): a checkpoint eval reaching vs-heuristic ≥50% with entropy inside its healthy band and no SPRT H0 decision; paste the eval output. Iterate the knobs within the design's stated bounds if the first validation misses; record every attempt.
  - Two recorded attempts in `design.md` (no knob iteration needed): attempt 1 reached 62% vs heuristic with in-band entropy; attempt 2 (resume) passed G2 at every eval (62–71%), entropy 0.45–0.81, and the SPRT decided H1 at iteration 150 — the first SPRT-decided promotion against the current vocabulary. Zero H0 decisions.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
  - Same gate picture as `fix-training-harness-for-constrained-hosts` 3.2: all non-test steps and rustdoc green; tests green except the two known-red `trained_agent` VocabHash failures, the same-family wasm parity abort, and the additional pre-existing `lorcana-cli` triage red proven present at HEAD (see the report's Unsure section).

