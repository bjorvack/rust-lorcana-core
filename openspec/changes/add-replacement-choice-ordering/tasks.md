# Tasks

## 1. Choice semantics

- [x] 1.1 Applicant collection: when more than one replacement applies to
  a proposed event, offer the affected player a typed choice
  (presentation order stable: self-replacement already applied, then
  victim-own, then id); chosen rewrite applies, remaining applicants
  re-evaluate against the rewritten event and silently drop when their
  expectation no longer matches (CR 6.5.7.2).
- [x] 1.2 Duplicate instances: multiple instances of the same effect
  offer an instance choice; the unchosen instances cease without
  applying, consuming receipts, or recording history (CR 6.5.8).
- [x] 1.3 Unscripted or declined choices fail loudly at the ordinary
  choice seam (no default ordering, no silent first-pick).

## 2. Tests

- [x] 2.1 Synthetic two-instance regression (SN10 Rapunzel shape): two
  applicable instances of one replacement on one event → the affected
  player chooses → one applies, the other ceases with no receipt
  consumption. (The card itself is set-10/uncommitted; its scenario
  lands with that set's batch.)
- [x] 2.2 Distinct-effect ordering: two different applicable
  replacements → player-chosen first applicant rewrites the event, the
  second applies only if it still matches.
- [x] 2.3 Self-replacement precedence unchanged: a self-replacement
  applies before the choice is offered (existing tests stay green).
- [x] 2.4 Single-applicant determinism unchanged: all existing
  rewrite/damage-rewrite tests pass unmodified (no new choice steps in
  committed scenarios).

## 3. Documentation

- [x] 3.1 `docs/engine-model.md`: the tracked-limitation note becomes an
  implemented-behavior note citing CR 6.5.3, 6.5.7.2–6.5.7.3, 6.5.8 and
  the SN10 ruling; remove the fixed-order description.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy
  `-D warnings`, tests, strict openspec validate, vocab check, doc
  build).

## Outcome notes (2026-12-30)

- Landed (a1e2cee). Both seams offer `ChoiceRequest::Replacement`
  (stable order: self first, then victim-own, then id); unchosen
  duplicates of the same identity `(applies_to, effect, duration)` cease
  without receipts/history; remaining applicants re-evaluate on the
  re-proposal pass. Scope deviations accepted at merge: the
  challenge-damage checkpoint lives in `turn/machine/**` (the
  allowed-list under-scoped it), and the conformance record's SN10 entry
  flipped to CONFORMS naming this change as owner (it cited the deleted
  fixed-order function).
- Interpretation recorded (agent Unsure c): the re-proposal/chaining
  pass runs only when the rewritten node proposes damage-shaped facts;
  non-damage rewrites are terminal. Multiple self-applicants are chosen
  among (CR 6.5.7.1); a lone self auto-applies.
- The synthetic two-instance and distinct-effect regressions are the
  vehicles (Rapunzel is set-10/uncommitted; its card scenario lands with
  that set's batch).
