# Tasks

## 1. Design

- [ ] 1.1 Design note (`design.md`): cite the 2026-12-29 divergence evidence and the 2026-12-18 stabilization follow-ups; name the concrete knob changes (old → new) and why each addresses either the 48%-ceiling or the entropy divergence; state what a validation pass looks like before the full promotion rerun.

## 2. Implement

- [ ] 2.1 Apply the retuned `PpoConfig` defaults with the design's rationale in comments; keep the entropy-floor halt; extend `train.rs` with CLI overrides for the retuned knobs (value-taking flags only, parser bug fixed separately by `fix-training-harness-for-constrained-hosts`).
- [ ] 2.2 Unit tests pinning the new defaults and the new flags.

## 3. Validate

- [ ] 3.1 Bounded validation run on this host (use the harness fixes: small `--eval-games`, `--no-anchors`, bounded `--max-minutes` cycles): a checkpoint eval reaching vs-heuristic ≥50% with entropy inside its healthy band and no SPRT H0 decision; paste the eval output. Iterate the knobs within the design's stated bounds if the first validation misses; record every attempt.

## 4. Gate

- [ ] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build), except the pre-existing stale trained artifact.
