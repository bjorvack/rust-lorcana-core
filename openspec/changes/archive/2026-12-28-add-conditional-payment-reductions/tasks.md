# Tasks

## 1. Vocabulary

- [x] 1.1 Add the condition field to `CreatePaymentReduction`; the reduction applies only while the condition holds.

## 2. Verification

- [x] 2.1 Machine tests: the reduction applies under the condition and expires when it stops holding; validation rejects unresolvable scopes.

## 3. Gate

- [x] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green.
  - Orchestrator gate 2026-12-28 on main: openspec 101/101, fmt, clippy `-D warnings`, card fmt, vocab up to date, all workspace suites green except the known pre-existing stale-artifact `lorcana-nn trained_agent` VocabHash pair, which this change does not touch.
