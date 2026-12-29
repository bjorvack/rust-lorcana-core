# Tasks

## 1. Family runner

- [x] 1.1 Parameterized scenario support in the declarative runner:
  typed parameters (card under test, names, amounts, zones, readiness,
  expected counts/amounts per design D4), manifest loading, and
  per-member instantiation.
- [x] 1.2 Execute each instance against the real turn machine; record
  per-instance results in the evidence registry with the member's
  quoted definition ID as the evidence key.
- [x] 1.3 Loud failures: unfillable parameter refuses at load; behavioral
  divergence fails the member instance by name; siblings unaffected;
  empty or member-less manifests refuse like empty expectations do.

## 2. Coverage integration

- [x] 2.1 `gaps`/coverage derivation: a passed family instance counts as
  the member's referenced executable evidence; a missing or failed
  instance never yields Verified. Register the family modules in
  `BEHAVIOR_SOURCES` per the single-registry rule.
- [x] 2.2 Convert one real family from the closed set-3 batches (the
  activated count-gate shape, `sleepys-flute`-pattern) to a parameterized
  family + manifest, with the formerly bespoke scenarios kept green
  during the transition.
  Airfoil is the only set-3 carrier of the shape (sleepys-flute/minnie
  are set-2); the template mirrors the committed `scenario::airfoil`
  scenario and the bespoke scenario stays green.

## 3. Documentation and tests

- [x] 3.1 `docs/testing.md`: family scenario authorship, manifest shape,
  evidence credit, and the divergence-failure rule; note the bespoke
  scenario rule is unchanged for complex cards.
- [x] 3.2 `docs/set-workflow.md`: the batch evidence step gains the
  family-first path (bind members, instantiate, review divergences).
  Landed with `add-proposed-encoding-contract` (13e28e2) — the docs
  agent owned this file.
- [x] 3.3 Tests: determinism (same manifest, identical runs), per-member
  credit, divergence naming, load refusal, and the gaps derivation for
  passed/failed/missing instances.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy
  `-D warnings`, tests, strict openspec validate, vocab check, doc
  build). Green in the implementing worktree (base de2d71d + the
  change); the orchestrator's post-merge gate on main is the final
  confirmation.
