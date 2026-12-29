# Design

## Context

The evidence model credits one card per scenario (`Per-card scenario
evidence`), and coverage re-derives status from referenced executable
evidence (`devtool::BEHAVIOR_SOURCES`, the `gaps` derivation). Batches
currently hand-write one declarative scenario per card; batch 03's
closed scenarios repeat the same arrange-act-assert skeleton with
different card names and amounts. The all-sets campaign multiplies that
cost by ~2,300 cards. Execution is cheap; authorship is the cost.

## Goals / Non-Goals

- Goals: author a behavior shape once, execute it per member, keep the
  per-card evidence rule and the loud-failure rules intact.
- Non-Goals: no weakening of the bespoke-scenario requirement for
  complex cards; no oracle-equality shortcut that skips execution; no
  cross-set family manifests in the first landing (families are
  per-set-scoped like the existing representative modules).

## Decisions

### D1 — Sharing authorship, not evidence

Each member gets its own executed instance and its own evidence key, so
the existing `Per-card scenario evidence` requirement is honored without
modification. Rejected: crediting members from a single executed run or
from oracle-equality with a verified sibling — that would weaken the
evidence contract and hide encoding divergence behind canonical-form
equality.

### D2 — Manifests live with the family modules

A family manifest (member card → parameter values) sits next to the
declarative scenario catalog, set-scoped like the existing per-set
representative modules. The runner reads manifests through the same
evidence registry the `gaps` reader uses, keeping one source of truth.

### D3 — Divergence is a named failure, never a family skip

A member whose encoding cannot fill the parameters fails at load; a
member whose behavior diverges fails at assertion. Either way the
member is named and gains no evidence, and siblings are unaffected.
This preserves the engine contradiction policy: a divergence becomes a
defect lead, not a softened family.

### D4 — Parameters are typed, small, and closed

The first landing supports the parameters batch 02–03 scenarios already
vary over: card under test, names, amounts, zones, readiness, expected
counts and amounts. Exotic parameters (orderings, multi-card
arrangements) stay bespoke per the existing flattening rule. The
closed parameter set keeps manifests reviewable.

## Risks / Trade-offs

- A family shape that was wrong once propagates to every member —
  mitigated by per-member execution (divergence still fails) and by the
  existing rule that behavior tests assert the documented rules reading.
- Manifest maintenance as members accumulate — accepted; a manifest row
  is one line against a full scenario.

## Migration Plan

Land with one real family converted (a batch-02/03 shape, e.g. the
activated count-gate family) plus its manifest, then adopt family-first
in subsequent batches. No change to existing committed scenarios.

## Open Questions

- Whether manifests live in RON next to the scenario catalog or in the
  evidence registry itself — resolved at implementation against the
  registry's loading path (D2); both satisfy the spec.
